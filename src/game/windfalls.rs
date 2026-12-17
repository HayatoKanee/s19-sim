//! Extra dice and grey-orb payments share the same inventory and finite
//! stock as other gifts. A recorded roll only overrides the prize stream.
use super::{rewards::Draw, seat::Seat};
use crate::season::{
    armory::Kind,
    economy::Grant,
    items::grant,
    odds::{table, Reward},
    schedule::Gift,
    windfalls::{Prize, Roll},
};
use serde::Serialize;

#[derive(Default, Serialize)]
pub(super) struct Record {
    pub rolls: Vec<Roll>,
    pub health: u16,
    packs: [Option<usize>; 3],
    egg: u8,
    egg_row: Option<u8>,
    pub(super) chaos: Option<crate::season::windfalls::Chaos>,
    grey_rows: Vec<u16>,
    grey_checks: usize,
}
impl Seat {
    pub(super) fn windfall_pick(&mut self, id: u16, pay: &mut Grant) {
        match id {
            97 => self.chaos(pay),
            190 => self.pack_reward(),
            171 | 196 | 285 => self.dice_reward(id, pay),
            286 | 287 => {
                let n = usize::from(id - 285);
                self.bonus_grey(n, n, pay);
            }
            _ => (),
        }
    }
    pub(super) fn pack_reward(&mut self) {
        use crate::season::packs;
        let index = self.stage - 2;
        if self.windfalls.packs[index].is_some() {
            return;
        }
        let roll = self.rewards.below(1000) as u16;
        let n = self.plan.packs[index]
            .map_or_else(|| packs::draw(self.stage, roll).unwrap(), |r| r - 1);
        self.windfalls.packs[index] = Some(n + 1);
        self.draws.extend(
            packs::rows(self.stage)[n]
                .1
                .iter()
                .map(|&(cost, rank)| match rank {
                    1 => Draw::Tier(cost),
                    2 => Draw::Pair(cost),
                    3 => Draw::Triple(cost),
                    _ => unreachable!(),
                }),
        );
    }
    pub(super) fn dice_reward(&mut self, id: u16, pay: &mut Grant) {
        let stage = self.stage;
        if self
            .windfalls
            .rolls
            .iter()
            .any(|v| v.id == id && v.stage == stage)
        {
            return;
        }
        let sampled = Roll::sample(id, stage, &mut self.rewards);
        let roll = self
            .plan
            .rolls
            .iter()
            .find(|r| r.id == id && r.stage == stage)
            .cloned()
            .unwrap_or(sampled);
        let outcome = roll.prize().expect("checked roll");
        self.windfalls.rolls.push(roll);
        use Gift::*;
        use Prize::*;
        let gifts: &[Gift] = match outcome {
            Single(1) => {
                pay.rolls += 6;
                &[]
            }
            Single(2) => &[Gold(10)],
            Single(3) => &[Gold(3), Pair(2)],
            Single(4) => &[Complete, Item(140)],
            Single(5) => {
                self.windfalls.health += 160;
                &[]
            }
            Single(6) => &[Emblem],
            Egg => {
                self.windfalls.egg = 3;
                &[]
            }
            LowTriple => {
                pay.gold += 4 + self.rewards.below(3) as i32;
                &[Item(146); 3]
            }
            HighTriple => &[Item(12)],
            Total(0) => {
                self.windfalls.health += 250;
                &[]
            }
            Total(1) => &[Pair(1), Pair(2), Pair(2), Pair(3)],
            Total(2) => {
                let part = 1 + self.rewards.below(8) as u16;
                for _ in 0..4 {
                    grant(&mut self.bag, part)
                }
                &[Item(140)]
            }
            Total(3) => &[Item(10), Component, Component],
            Stage { stage: 2, row: 0 } => &[Gold(9)],
            Stage { stage: 2, row: 1 } => &[Cost(4); 2],
            Stage { stage: 2, row: 2 } => &[
                Armory(Kind::Component),
                Armory(Kind::Component),
                Item(140),
                Item(140),
                Item(140),
            ],
            Stage { stage: 2, row: 3 } => &[Armory(Kind::Artifact)],
            Stage { stage: 2, row: 4 } => &[Item(11)],
            Stage { stage: 3, row: 0 } => &[Gold(15)],
            Stage { stage: 3, row: 1 } => &[Item(146), Item(146), Gold(5)],
            Stage { stage: 3, row: 2 } => &[Armory(Kind::Completed), Gold(3)],
            Stage { stage: 3, row: 3 } => &[Component; 3],
            Stage { stage: 3, row: 4 } => &[Emblem; 2],
            Stage { stage: 4, row: 0 } => &[Gold(18)],
            Stage { stage: 4, row: 1 } => &[Cost(5), Cost(5), Gold(3)],
            Stage { stage: 4, row: 2 } => &[Item(143), Gold(5)],
            Stage { stage: 4, row: 3 } => &[Component, Component, Complete],
            Stage { stage: 4, row: 4 } => &[Cost(5), Cost(5), Cost(5), Item(147)],
            _ => unreachable!(),
        };
        for &g in gifts {
            self.gift(id, g, pay);
        }
    }
    pub(super) fn hatch_roll_egg(&mut self, pay: &mut Grant) {
        if self.windfalls.egg == 0 {
            return;
        }
        self.windfalls.egg -= 1;
        if self.windfalls.egg == 0 {
            pay.gold += 5;
            grant(&mut self.bag, 11);
            let mut pool = crate::rules::RULES
                .units
                .iter()
                .filter(|v| v.cost == 5 && !v.gated)
                .map(|v| v.key)
                .collect::<Vec<_>>();
            self.rewards.shuffle(&mut pool);
            self.draws
                .extend(pool.into_iter().take(2).map(Draw::Specific));
        }
    }

    // One independent check per source orb, including the initial grant.
    // Extra orbs do not recursively trigger further bonus rolls.
    pub(super) fn bonus_grey(&mut self, opened: usize, guaranteed: usize, pay: &mut Grant) {
        if !self
            .account
            .cards()
            .iter()
            .any(|id| matches!(id, 286 | 287))
        {
            return;
        }
        let extra = (0..opened).filter(|_| self.rewards.below(100) < 35).count();
        self.windfalls.grey_checks += opened;
        let t = table(if self.stage < 3 { "grey_1_2" } else { "grey_3" }).unwrap();
        for _ in 0..guaranteed + extra {
            let row = t.draw(&mut self.rewards).unwrap();
            self.windfalls.grey_rows.push(row.row);
            for (&kind, &n) in &row.bundle {
                let gift = match kind {
                    Reward::Gold => Gift::Gold(1),
                    Reward::Reforger => Gift::Item(140),
                    Reward::Remover => Gift::Item(141),
                    Reward::LesserDuplicator => Gift::Item(146),
                    Reward::Tier1 => Gift::Cost(1),
                    Reward::Tier2 => Gift::Cost(2),
                    Reward::Tier3 => Gift::Cost(3),
                    _ => unreachable!("untabulated grey orb reward"),
                };
                for _ in 0..n {
                    self.gift(286, gift, pay);
                }
            }
        }
    }
}

impl Seat {
    // Recorded payouts take precedence over the optional table draw.
    fn chaos(&mut self, pay: &mut Grant) {
        use crate::season::windfalls::Chaos;
        use Gift::*;
        let Some(prize) = self.plan.chaos.or_else(|| {
            self.sampling_tables
                .then(|| Chaos::sample(&mut self.rewards))
        }) else {
            self.pending_rewards.push("chaos_outcome".into());
            return;
        };
        let gifts: &[Gift] = match prize {
            Chaos::Gold => &[Gold(58)],
            Chaos::Experience => &[Xp(64)],
            Chaos::Rolls => {
                pay.rolls += 40;
                &[]
            }
            Chaos::Gloves => &[Item(40), Item(40), Item(40), Item(141)],
            Chaos::Radiant => &[Item(144), Gold(8), Item(141)],
            Chaos::Chests => &[Item(143), Item(143), Item(143), Item(141)],
            Chaos::Parts => &[Distinct; 6],
            Chaos::Spatula => &[
                Item(9),
                Item(10),
                Armory(Kind::Component),
                Armory(Kind::Component),
            ],
            Chaos::Egg => {
                self.tracks
                    .iter_mut()
                    .find(|t| t.id == 97)
                    .expect("selected chaos")
                    .remaining = 11;
                &[Armory(Kind::Completed)]
            }
            Chaos::Golem => {
                self.pending_rewards.push("rngolem".into());
                &[]
            }
        };
        self.windfalls.chaos = Some(prize);
        // A distinct-component reward uses its own set of components.
        let prev = std::mem::take(&mut self.components);
        for &v in gifts {
            self.gift(97, v, pay);
        }
        self.components = prev;
    }
    pub(super) fn open_golden_egg(&mut self, pay: &mut Grant) {
        use Gift::*;
        let generated = crate::season::windfalls::golden_prize(self.rewards.below(100));
        let row = self.plan.egg.unwrap_or(generated);
        self.windfalls.egg_row = Some(row);
        let gifts: &[Gift] = match row {
            1 => &[Gold(88), Item(11)],
            2 => &[Item(11), Item(11), Item(40), Gold(30)],
            3 => &[Item(11), Item(130), Item(40), Gold(25)],
            4 => &[Radiant, Radiant, Item(11), Gold(10)],
            5 => &[
                Item(72),
                Item(73),
                Item(97),
                Item(147),
                Item(141),
                Item(141),
                Gold(25),
            ],
            6 => &[Complete, Artifact, Gold(10), Item(141), Item(11), Radiant],
            7 => &[
                Item(11),
                Item(147),
                Item(147),
                Cost(5),
                Cost(5),
                Cost(5),
                Cost(5),
                Gold(30),
            ],
            8 => &[
                Item(25),
                Item(37),
                Item(22),
                Item(11),
                Item(29),
                Item(31),
                Item(141),
                Gold(10),
            ],
            _ => unreachable!(),
        };
        for &v in gifts {
            self.gift(116, v, pay);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::season::lobby::Plan;
    fn fixture(id: u16, stage: usize, faces: &[u8]) -> Seat {
        let mut seat = Seat::new(15, 1, Plan::default(), 2, None);
        seat.stage = stage;
        seat.account
            .pick(id, stage, 100, 0, &mut seat.cards)
            .unwrap();
        if !faces.is_empty() {
            seat.plan.rolls.push(Roll {
                id,
                stage,
                faces: faces.to_vec(),
            });
        }
        seat
    }
    #[test]
    fn secret_egg_matures_once_without_the_sum_reward() {
        let mut a = fixture(171, 3, &[6, 2, 6]);
        let mut pay = Grant::default();
        a.windfall_pick(171, &mut pay);
        for _ in 0..2 {
            a.hatch_roll_egg(&mut pay);
        }
        assert!(a.bag.is_empty());
        assert_eq!(pay.gold, 0);
        for _ in 0..3 {
            a.hatch_roll_egg(&mut pay);
        }
        assert_eq!(a.bag, [11]);
        assert_eq!(pay.gold, 5);
        assert_eq!(a.draws.len(), 2);
        assert_ne!(a.draws[0], a.draws[1]);
    }
    #[test]
    fn rounds_are_relative_to_stage_not_decision_count() {
        let mut a = fixture(285, 2, &[1, 2, 3]);
        let mut pay = Grant::default();
        a.windfall_pick(285, &mut pay);
        for stage in [3, 4] {
            a.stage = stage;
            a.plan.rolls.push(Roll {
                id: 285,
                stage,
                faces: vec![2, 1, 3],
            });
            a.dice_reward(285, &mut pay);
            a.dice_reward(285, &mut pay);
        }
        assert_eq!(pay.gold, 42);
        assert_eq!(a.windfalls.rolls.len(), 3);
    }
    #[test]
    fn bonus_grey_keeps_stage_support_and_stops_after_source_orbs() {
        for (id, stage, lo) in [(286, 2, 141), (287, 3, 146)] {
            let mut a = fixture(id, stage, &[]);
            let mut pay = Grant::default();
            a.windfall_pick(id, &mut pay);
            let n = usize::from(id - 285);
            assert!((n..=2 * n).contains(&a.windfalls.grey_rows.len()));
            a.bonus_grey(10000, 0, &mut pay);
            assert_eq!(a.windfalls.grey_checks, 10000 + n);
            assert!((3300..3700).contains(&a.windfalls.grey_rows.len()));
            assert!(a
                .windfalls
                .grey_rows
                .iter()
                .all(|v| (lo..lo + 5).contains(v)));
        }
    }
}
