//! Per-seat quest state. Derived progress is separated from current currency.
//! Cumulative counters are advanced only on a real player fight.
use crate::{
    rng::Random,
    rules::{counts, Piece, RULES},
};
use serde::{Deserialize, Serialize};

pub fn earned_emblems(previous: u16, now: u16) -> usize {
    const BEATS: [u16; 13] = [
        15, 105, 210, 345, 585, 825, 1035, 1260, 1485, 1735, 1985, 2485, 4985,
    ];
    BEATS
        .into_iter()
        .filter(|&n| previous < n && n <= now)
        .count()
}

pub const COLLABS: [&[usize]; 40] = [
    &[10, 17, 18, 44, 47, 74],
    &[1, 17, 26, 61, 69],
    &[4, 9, 22, 34, 39, 86],
    &[6, 17, 22, 35, 52],
    &[3, 10, 28, 34, 61],
    &[1, 4, 19, 33, 52],
    &[3, 11, 20, 22, 47, 54],
    &[0, 3, 22, 43, 55],
    &[9, 12, 27, 35, 65],
    &[1, 4, 18, 28, 39, 59],
    &[3, 12, 26, 39, 44, 81],
    &[1, 12, 19, 27, 46, 88],
    &[11, 14, 26, 34, 37],
    &[0, 1, 18, 19, 27, 56],
    &[2, 25, 29, 39, 41, 83],
    &[6, 20, 28, 36, 60],
    &[2, 14, 19, 43, 53],
    &[6, 9, 28, 37, 56, 87],
    &[6, 18, 29, 43, 56, 89],
    &[2, 12, 29, 37, 49],
    &[2, 10, 22, 40, 65],
    &[9, 14, 28, 44, 47, 83],
    &[12, 14, 20, 41, 55],
    &[11, 25, 29, 35, 53],
    &[9, 19, 22, 36, 69],
    &[6, 25, 27, 34, 68],
    &[0, 19, 28, 37, 54],
    &[1, 10, 20, 43, 49],
    &[2, 11, 20, 44, 47, 86],
    &[0, 14, 26, 35, 67],
    &[10, 11, 27, 36, 63, 78],
    &[6, 12, 18, 40, 53],
    &[1, 19, 29, 41, 60],
    &[4, 22, 29, 37, 67],
    &[9, 11, 26, 43, 52],
    &[4, 14, 25, 39, 40, 74],
    &[2, 6, 22, 46, 56, 81],
    &[3, 28, 29, 35, 39, 74],
    &[14, 17, 20, 34, 65],
    &[0, 22, 27, 41, 49],
];

pub fn guest_mask(index: usize) -> Option<u128> {
    Some(
        COLLABS
            .get(index)?
            .iter()
            .fold(1u128 << 93, |m, k| m | (1 << k)),
    )
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Counters {
    pub captivated_ticks: i32,
    /// Bit i denotes the i-th ordinary opponent, never a summoned actor.
    pub recruit_slots: u32,
    pub spotlight_triggers: i32,
    pub spotlight_gold: i32,
    pub cheers: i32,
    pub inspirations: i32,
    pub composer_damage: i32,
    pub score: i32,
    pub extra_heat: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tour: Option<super::tours::Credit>,
    pub mix_gold: i32,
    pub meeps: u16,
    pub pinata_gold: i32,
    pub solo_kills: i32,
    pub contract_kills: i32,
    pub executions: u16,
    pub idol_takedowns: u16,
    pub lightning_kills: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_victim: Option<usize>,
    pub physical: i32,
    pub taken: i32,
    pub mana: i32,
    pub attacks: i32,
    pub swift: i32,
}

#[derive(Debug, Default, Serialize)]
pub struct Quests {
    pub totals: Counters,
    pub band: Vec<u8>,
    pub offer: Option<u8>,
    pub bling: i32,
    pub earned: i32,
    pub b_losses: i32,
    pub rounds: i32,
    pub b_side: bool,
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Rewards {
    pub health: i32,
    pub xp: i32,
    pub copies: i32,
}

impl Quests {
    pub fn refresh(&mut self, board: &[Piece], level: usize, rng: &mut Random) {
        self.offer = None;
        if self.band.len() >= 5 || !board.iter().any(|u| u.0 == 43) {
            return;
        }
        let mut ticket = rng.below(100) as i32;
        for (i, &w) in RULES.odds[level.min(10)].iter().enumerate() {
            ticket -= w;
            if ticket < 0 {
                let tier = 1 + i as u8;
                if !self.band.contains(&tier) {
                    self.offer = Some(tier);
                }
                return;
            }
        }
    }
    pub fn can_buy(&self, team: &[Piece], gold: i32) -> bool {
        self.offer.is_some_and(|t| {
            (1..=5).contains(&t) && i32::from(t) <= gold && !self.band.contains(&t)
        }) && team.iter().any(|p| p.0 == 43)
    }
    pub fn buy(&mut self, team: &[Piece], gold: &mut i32) -> Result<(), &'static str> {
        if !self.can_buy(team, *gold) {
            return Err("no available affordable instrument");
        }
        let tier = self.offer.take().unwrap();
        self.band.push(tier);
        self.band.sort_unstable();
        *gold -= i32::from(tier);
        Ok(())
    }
    pub fn after_pvp(&mut self, team: &[Piece], delta: Counters, kills: i32, won: bool) -> Rewards {
        self.after_pvp_members(counts(team)[7], delta, kills, won)
    }
    pub fn after_pvp_members(
        &mut self,
        count: usize,
        delta: Counters,
        kills: i32,
        won: bool,
    ) -> Rewards {
        let mut result = Rewards::default();
        self.totals.captivated_ticks += delta.captivated_ticks;
        self.totals.spotlight_triggers += delta.spotlight_triggers;
        self.totals.spotlight_gold += delta.spotlight_gold;
        self.totals.cheers += delta.cheers;
        let before = self.totals.inspirations;
        self.totals.inspirations += delta.inspirations;
        result.copies = self.totals.inspirations / 7 - before / 7;
        self.totals.composer_damage += delta.composer_damage;
        self.totals.score += delta.score;
        self.totals.extra_heat += delta.extra_heat;
        self.totals.contract_kills += delta.contract_kills;
        self.totals.mix_gold += delta.mix_gold;
        self.totals.meeps += delta.meeps;
        self.totals.pinata_gold += delta.pinata_gold;
        self.totals.solo_kills += delta.solo_kills;
        self.totals.executions += delta.executions;
        self.totals.idol_takedowns += delta.idol_takedowns;
        self.totals.lightning_kills += delta.lightning_kills;
        self.totals.physical += delta.physical;
        self.totals.taken += delta.taken;
        self.totals.mana += delta.mana;
        self.totals.attacks += delta.attacks;
        self.totals.swift += delta.swift;

        if count < 3 {
            self.b_losses = 0;
            return result;
        }
        self.rounds += 1;
        let gain = if self.b_side {
            if count >= 5 {
                result.health = 2;
                result.xp = 2;
            }
            if won {
                self.b_losses = 0;
                self.bling = self.bling * 80 / 100;
                0
            } else {
                self.b_losses += 1;
                20 + 4 * self.b_losses
            }
        } else {
            self.b_losses = 0;
            4 * kills + 20 * i32::from(won)
        };
        self.bling += gain;
        self.earned += gain;
        result
    }
    pub fn unlocks(&self, level: usize) -> impl Iterator<Item = usize> {
        [
            (62, self.totals.captivated_ticks >= 1100),
            (72, self.earned >= 320),
            (75, self.totals.cheers >= 250),
            (
                90,
                self.band.len() == 5 && self.totals.composer_damage >= 60000,
            ),
            (93, level >= 10 && self.totals.inspirations >= 20),
        ]
        .into_iter()
        .filter_map(|(k, yes)| yes.then_some(k))
    }
}

pub use super::beach::{all_tiers, instruments, instruments_with_gear};
