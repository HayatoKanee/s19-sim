//! Distinct bearers set the breakpoint. Personal bonuses still refer to
//! individual copies. Heartsteel selectors count their own guest and emblems.
use super::{Gear, Model, OpeningChoices};
use crate::{
    rules::{counts, Piece, RULES},
    unit::{mul_div, round, Unit},
};
use Gear::*;

/// A feature grants one membership, never a physical item or an item slot.
/// It is independent from a lobby-wide collaboration and the instrument shop.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Band {
    #[default]
    #[serde(skip)]
    Unselected,
    IonicSpark,
    Pentakill,
    Heartsteel,
    TrueDamage,
    Kda,
}

impl Band {
    pub fn group(self) -> Option<usize> {
        Some(match self {
            Self::Unselected => return None,
            Self::IonicSpark => 0,
            Self::Pentakill => 2,
            Self::Heartsteel => 6,
            Self::TrueDamage => 7,
            Self::Kda => 10,
        })
    }
    #[inline]
    pub(crate) fn bits(self, key: usize) -> u32 {
        if key == 93 {
            self.group().map_or(0, |g| 1 << g)
        } else {
            0
        }
    }
    pub(crate) fn grouped(self, team: &[Piece], gear: &[Vec<Gear>], model: Model) -> [usize; 27] {
        let mut c = grouped(team, gear, model);
        self.include(&mut c, team, gear, model);
        c
    }
    pub(crate) fn include(
        self,
        c: &mut [usize; 27],
        team: &[Piece],
        gear: &[Vec<Gear>],
        model: Model,
    ) {
        if let Some(g) = self.group() {
            if let Some(i) = team.iter().position(|p| p.0 == 93) {
                let items = gear.get(i).map_or(&[][..], Vec::as_slice);
                c[g] += usize::from(membership(93, items, model) & (1 << g) == 0);
            }
        }
    }
}

impl Gear {
    pub fn group(self) -> Option<usize> {
        Some(match self {
            IonicEmblem => 0,
            Frontman => 1,
            PentakillEmblem => 2,
            ClassicalEmblem => 4,
            SlayerEmblem => 5,
            Heartsteel => 6,
            TrueDamageEmblem => 7,
            Bodyguard => 8,
            HyperpopEmblem => 9,
            KdaEmblem => 10,
            ProdigyEmblem => 12,
            RockEmblem => 13,
            JuggernautEmblem => 14,
            BeachPopEmblem => 15,
            Swiftstriker => 16,
            ArcanistEmblem => 17,
            IllbeatsEmblem => 18,
            JazzEmblem => 20,
            HitmakerEmblem => 21,
            ChoreographerEmblem => 22,
            RenegadeEmblem => 23,
            ManagerEmblem => 24,
            _ => return None,
        })
    }
}
pub(crate) fn arcanist_bonus(member: bool, count: usize) -> i32 {
    let tier = (count / 2).min(3);
    if member {
        25 * tier as i32
    } else {
        [0, 12, 18, 30][tier]
    }
}

pub(crate) fn membership(key: usize, items: &[Gear], model: Model) -> u32 {
    let mut bits = RULES.units[key].groups;
    for &g in items {
        if let Some(id) = g.group() {
            if model == Model::Calibrated || matches!(g, Frontman | Swiftstriker) {
                bits |= 1 << id;
            }
        }
    }
    bits
}

pub(crate) fn grouped(team: &[Piece], gear: &[Vec<Gear>], model: Model) -> [usize; 27] {
    let mut c = counts(team);
    if gear.is_empty() {
        return c;
    }
    let mut added = [0u128; 27];
    for (p, items) in team.iter().zip(gear) {
        let mut bits = membership(p.0, items, model) & !RULES.units[p.0].groups;
        while bits != 0 {
            let g = bits.trailing_zeros() as usize;
            added[g] |= 1 << p.0;
            bits &= bits - 1;
        }
    }
    for (n, extra) in c.iter_mut().zip(added) {
        *n += extra.count_ones() as usize;
    }
    c
}

pub(crate) fn active_mask(counts: &[usize; 27], kda_stars: usize) -> u32 {
    const MIN: [usize; 27] = [
        3, 2, 3, 2, 2, 2, 1, 3, 2, 2, 3, 2, 2, 3, 2, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 2,
    ];
    MIN.into_iter()
        .enumerate()
        .fold(0u32, |mask, (group, min)| {
            let n = if group == 10 {
                kda_stars
            } else {
                counts[group]
            };
            mask | (u32::from(n >= min) << group)
        })
}

/// The changing collaboration is a regular breakpoint, but cannot contribute
/// an emblem. Keep it separate from the mask of permanent group IDs.
pub(crate) fn active_total(c: &[usize; 27], kda: usize, team: &[Piece], guests: u128) -> usize {
    active_mask(c, kda).count_ones() as usize + usize::from(collaborators(team, guests) >= 3)
}

pub(crate) fn collaborators(team: &[Piece], guests: u128) -> u32 {
    if guests == 0 {
        return 0;
    }
    let keys = team.iter().fold(0u128, |bits, p| bits | (1 << p.0));
    (keys & guests).count_ones()
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Lineup {
    pub stars: usize,
    pub jazz_health: i32,
    pub jazz_amp: i32,
    pub featured: u32,
    pub player: i32,
    pub spotlight: Option<i32>,
    b_side: bool,
}

impl Lineup {
    pub(crate) fn from(
        team: &[Piece],
        gear: &[Vec<Gear>],
        model: Model,
        c: &[usize; 27],
        choices: OpeningChoices,
    ) -> Self {
        let mut levels = [0; 94];
        let mut candidates = Vec::new();
        let mut chosen = 0;
        for (i, p) in team.iter().enumerate() {
            let items = gear.get(i).map_or(&[][..], |g| g.as_slice());
            let bits = membership(p.0, items, model) | choices.feature.bits(p.0);
            if bits & (1 << 10) != 0 {
                levels[p.0] = levels[p.0].max(p.1);
            }
            if model == Model::Calibrated && c[21] >= 2 && bits & (1 << 21) != 0 {
                if items.contains(&HitmakerEmblem) {
                    chosen |= 1u32 << p.2;
                } else {
                    candidates.push((std::cmp::Reverse(items.len()), std::cmp::Reverse(p.1), p.2));
                }
            }
        }
        let stars = levels.iter().sum();
        if model != Model::Calibrated {
            return Self {
                stars,
                ..Default::default()
            };
        }
        candidates.sort_unstable();
        for (_, _, cell) in candidates.into_iter().take(if c[21] >= 4 { 2 } else { 1 }) {
            chosen |= 1u32 << cell;
        }
        let active = active_total(c, stars, team, choices.guests) as i32;
        let (health, amp) = match c[20] {
            0 | 1 => (0, 0),
            2 => (100, 100),
            3 => (150, 150),
            _ => (200, 175),
        };
        Self {
            stars,
            jazz_health: health * active,
            jazz_amp: amp * active,
            featured: chosen,
            player: i32::from(choices.player),
            spotlight: choices.spotlight,
            b_side: choices.b_side,
        }
    }
    pub(crate) fn song(self) -> i32 {
        if self.stars >= 10 {
            125
        } else {
            100
        }
    }
    pub(crate) fn deploy(self, u: &mut Unit, cell: i32, groups: u32, c: &[usize; 27]) {
        let member = |i: usize| groups & (1u32 << i) != 0;
        let front = cell < 14;
        if self.jazz_amp != 0 {
            u.amp += round(self.jazz_amp);
            let bonus = mul_div(u.max, self.jazz_health, 10_000);
            u.max += bonus;
            u.hp += bonus;
        }
        if c[26] >= 2 && member(26) {
            let stat = 2 * self.player;
            u.power += stat;
            u.bonus += stat;
            u.armor += stat;
            u.resist += stat;
            if c[26] >= 3 {
                let hp = mul_div(u.max, stat, 100);
                u.hp += hp;
                u.max += hp;
            }
        }
        if c[21] >= 2 && member(21) {
            u.bonus += if self.featured & (1 << cell) != 0 {
                if c[21] >= 4 {
                    40
                } else {
                    20
                }
            } else {
                12
            };
        }
        if c[23] >= 2 && member(23) {
            let n = c[23].min(5) - 2;
            u.crit += [15, 20, 25, 35][n];
            let s = u.study.get_or_insert_with(Default::default);
            s.items.crit_extra += [12, 16, 20, 22][n] + 10 * i32::from(s.spell_crit);
            s.spell_crit = true;
            s.traits.renegade = if n == 3 { 10 } else { 0 };
        }
        if u.wears(JuggernautEmblem) {
            u.amp += u.max / 1000 * 5;
        }
        if u.wears(ChoreographerEmblem) {
            if front {
                u.study.as_mut().unwrap().received += 25;
            } else {
                u.tempo += round(u.stats().speed * 20);
            }
        }
        if c[22] >= 2 {
            let n = c[22].min(5) - 2;
            let scale = 1 + i32::from(member(22));
            if front {
                let shield = u.shield_amount([150, 225, 375, 550][n] * scale);
                u.shield += shield;
                u.study.get_or_insert_with(Default::default).reserved += shield;
            } else {
                u.amp += [6, 9, 13, 18][n] * scale;
            }
        }
        if c[5] >= 2 && member(5) {
            u.study.get_or_insert_with(Default::default).traits.dance =
                [0, 20, 35, 55][(c[5] / 2).min(3)];
        }
        if c[10] > 0 && self.stars >= 3 && member(10) {
            // Both observed meters grow at the eight-second mark even
            // below the shield breakpoint. Use a second additive discount
            // on the original cost, preserving unrelated cap adjustments.
            let cap = u.stats().cap;
            let percent = if self.stars >= 10 { 10 } else { 8 };
            u.study.get_or_insert_with(Default::default).traits.reprise =
                round(cap * (100 - percent)) - round(cap * (100 - 2 * percent));
        }
        if c[10] > 0 && self.stars >= 5 && member(10) {
            let s = &mut u.study.get_or_insert_with(Default::default).traits;
            s.song = self.song();
            s.tempo = self.stars >= 7;
        }
        if self.spotlight == Some(cell) && c[24] >= 2 {
            u.study.get_or_insert_with(Default::default).traits.manager = c[24];
            u.spotlight(0);
        }
        if c[25] > 0 {
            u.study.get_or_insert_with(Default::default).traits.rnb = true;
        }
        if member(15) && c[15] >= 7 {
            u.study.get_or_insert_with(Default::default).traits.breeze = true;
        }
        if member(0) && c[0] >= 3 {
            u.study.get_or_insert_with(Default::default).traits.gift = c[0];
        }
        if member(12) && c[12] >= 5 {
            u.study.get_or_insert_with(Default::default).traits.prodigy = true;
        }
        if member(3) && c[3] >= 2 {
            u.study.get_or_insert_with(Default::default).traits.ricochet = c[3];
        }
        if member(7) && c[7] >= 3 && !self.b_side {
            u.study
                .get_or_insert_with(Default::default)
                .traits
                .extra_true = if c[7] >= 5 { 30 } else { 18 };
        }
        if member(4) && c[4] >= 2 {
            u.study
                .get_or_insert_with(Default::default)
                .traits
                .classical = c[4];
        }
        if member(19) && c[19] >= 2 {
            u.study.get_or_insert_with(Default::default).traits.edm = true;
        }
    }
}

#[derive(Default, Clone, Copy)]
pub(crate) struct Traits {
    pub feature: Band,
    pub manager: usize,
    pub rnb: bool,
    pub breeze: bool,
    pub gift: usize,
    pub prodigy: bool,
    pub ricochet: usize,
    pub extra_true: i32,
    pub classical: usize,
    pub edm: bool,
    pub renegade: i32,
    pub reprise: i32,
    pub song: i32,
    pub song_shield: i32,
    pub tempo: bool,
    pub dance: i32,
    pub captivated: i32,
    pub added_amp: i32,
}

impl Unit {
    pub(crate) fn traits(&self) -> Traits {
        self.study
            .as_ref()
            .map_or_else(Default::default, |s| s.traits)
    }
    pub(crate) fn spotlight(&mut self, t: i32) {
        let stronger = self
            .study
            .as_ref()
            .is_some_and(|s| s.benefits.stronger_spot);
        let amount = if stronger { 9 } else { 6 };
        self.bonus += amount;
        self.power += amount;
        if self.traits().manager >= 3 {
            self.gain(if stronger { 1200 } else { 800 }, t);
        }
    }
    pub(crate) fn trait_tick(&mut self, t: i32) {
        let a = self.traits();
        if a.manager >= 2 && t > 0 && t % 20 == 0 {
            self.spotlight(t);
        }
        if a.breeze && t > 0 && t % 40 == 0 {
            self.heal(self.max / 5, t);
            self.gain(3000, t);
        }
        if t == 32 && a.reprise > 0 {
            self.study.as_mut().unwrap().traits.reprise = 0;
            // Do not create mana or a refund by shrinking the meter.
            if self.cap > 0 && !matches!(self.key, 1 | 55 | 92) {
                self.cap = (self.cap - a.reprise).max(1);
                self.mana = self.mana.min(self.cap);
                self.overflow = self.overflow.min(self.cap);
            }
        }
        if a.song != 0 && matches!(t, 0 | 32 | 64) {
            let old = a.song_shield;
            let next = if t == 64 {
                0
            } else {
                self.shield_amount(mul_div(self.max, 12 * a.song, 10_000))
            };
            self.shield += next - old;
            self.study.as_mut().unwrap().traits.song_shield = next;
        }
    }
    pub(crate) fn extra_tempo(&self, t: i32) -> i32 {
        let Some(s) = &self.study else { return 0 };
        let a = s.traits;
        let mut pct = 0;
        if s.personal.rage_until > t {
            pct += 200 * (s.personal.rage_until - t) / 24;
        }
        if a.tempo && t <= 64 {
            pct += 45 * a.song * (32 - (t - 1) % 32) / 3200;
        }
        if a.dance != 0 {
            pct += mul_div(a.dance, self.max - self.hp, self.max);
        }
        if pct == 0 {
            0
        } else {
            round(self.stats().speed * pct)
        }
    }
}
