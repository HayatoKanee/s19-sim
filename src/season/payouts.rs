//! Optional season prize tables. The catalog is independent from combat.
//! Each draw covers the alternatives for one tier. Progress and purchases
//! do not share an RNG stream with pairings, shop rolls or the battle.
use super::{armory::Kind, schedule::Gift};
use crate::rng::Random;
use serde::Serialize;

pub const BLING: [i32; 12] = [0, 30, 60, 100, 150, 225, 300, 400, 500, 600, 800, 1000];
pub const HYPE: [i32; 19] = [
    5, 15, 50, 100, 200, 350, 450, 600, 750, 900, 1050, 1300, 1600, 2050, 2400, 2650, 2900, 3300,
    3750,
];
pub const SCORE: [i32; 8] = [
    50000, 80000, 125000, 175000, 275000, 500000, 700000, 1000000,
];
const ROWS: [usize; 12] = [2, 3, 3, 4, 4, 4, 4, 5, 4, 4, 3, 2];

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Bling,
    Hype,
    Score,
    Ionic,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Prize {
    pub source: Source,
    pub threshold: i32,
    pub option: usize,
    pub gifts: Vec<Gift>,
}

pub fn bling_tier(n: i32) -> usize {
    BLING.partition_point(|&x| x <= n).saturating_sub(1)
}

fn different(items: &mut Vec<Gift>, pool: std::ops::Range<u16>, amount: usize, rng: &mut Random) {
    let mut options = pool.collect::<Vec<_>>();
    for _ in 0..amount {
        items.push(Gift::Item(options.swap_remove(rng.below(options.len()))))
    }
}

/// The 33% listings represent three equiprobable branches, not a silent
/// fourth 1% outcome. Use the supplied zero-based branch for replay tests.
pub fn cashout(tier: usize, branch: usize, rng: &mut Random) -> Option<Prize> {
    use Gift::*;
    if branch >= *ROWS.get(tier)? {
        return None;
    }
    let anvil = Armory(Kind::Completed);
    let mut gifts = match (tier, branch) {
        (0, 0) => vec![Item(141)],
        (0, 1) => vec![Item(140)],
        (1, 0) => vec![Gold(2)],
        (1, 1) => vec![Cost(2)],
        (1, 2) => vec![Unit(27)],
        (2, 0) => vec![Cost(2), Cost(3)],
        (2, 1) => vec![Gold(5)],
        (2, 2) => vec![Item(146)],
        (3, 0) => vec![Component],
        (3, 1) => vec![Gold(9)],
        (3, 2) => vec![Cost(3); 3],
        (3, 3) => vec![Gold(3), Unit(38), Unit(44)],
        (4, 0) => vec![Gold(6), Cost(3), Cost(3)],
        (4, 1) => vec![Gold(5), Item(146)],
        (4, 2) => vec![Gold(4), Component],
        (4, 3) => vec![Component, Unit(27), Unit(38)],
        (5, 0) => vec![Gold(2), Emblem],
        (5, 1) => vec![Gold(4), Component, Cost(4)],
        (5, 2) => vec![Component; 2],
        (5, 3) => vec![Gold(12), Component],
        (6, 0) => vec![Gold(10)],
        (6, 1) => vec![Gold(7), Component, Cost(4), Cost(4)],
        (6, 2) => vec![Gold(10), Complete, Item(140)],
        (6, 3) => vec![Gold(2), Item(68), Component],
        (7, 0) => vec![Gold(8)],
        (7, 1) => vec![Item(143), Complete, Cost(4), Cost(4)],
        (7, 2) => vec![Gold(15), Item(9), Item(10)],
        (7, 3) => vec![Item(68), DifferentUnits(5, 2)],
        (7, 4) => vec![Gold(4), Armory(Kind::Artifact), Complete],
        (8, 0) => vec![Gold(55), Item(144)],
        (8, 1) => vec![Gold(10), Item(11), Item(144)],
        (8, 2) => vec![Item(144), Radiant, Item(140), Cost(5), Cost(5)],
        (8, 3) => vec![Gold(8), anvil, anvil, Item(144)],
        (9, 0) => vec![Gold(25), Item(11), Item(143), Item(144), Item(141)],
        (9, 1) => vec![Gold(10), Item(144), Item(141), Pair(5)],
        (9, 2) => vec![
            Gold(20),
            Item(29),
            Item(114),
            Item(31),
            Item(141),
            Item(141),
        ],
        (9, 3) => vec![Gold(30), anvil, anvil, Item(115), Item(141)],
        (10, 0) => vec![
            Gold(50),
            Item(95),
            Item(98),
            Item(11),
            Item(11),
            Item(144),
            Item(144),
        ],
        (10, 1) => vec![Gold(30), Item(142), Pair(5)],
        (10, 2) => vec![Gold(45), Item(115), Item(119), Item(108), Item(11)],
        (11, 0) => vec![Gold(100), Item(11 + rng.below(3) as u16)],
        (11, 1) => vec![Triple(5), Item(11 + rng.below(3) as u16), Item(134)],
        _ => unreachable!(),
    };
    match (tier, branch) {
        (6, 0) | (7, 3) => different(&mut gifts, 1..9, 2, rng),
        (7, 0) => different(&mut gifts, 1..9, 4, rng),
        (9, 1) => different(&mut gifts, 14..50, 3, rng),
        (9, 2) => gifts.extend([Unit(66), Unit(67)].repeat(3)),
        (9, 3) => gifts.extend([Unit(72); 3]),
        (10, 0) => gifts.extend([Unit(81); 3]),
        (10, 1) => {
            different(&mut gifts, 104..140, 5, rng);
            gifts.extend([Item(141); 5]);
        }
        (10, 2) => gifts.extend([Unit(87), Unit(72)].repeat(3)),
        (11, 0) => {
            different(&mut gifts, 104..140, 3, rng);
            gifts.extend([Item(147); 8]);
        }
        _ => (),
    }
    Some(Prize {
        source: Source::Bling,
        threshold: BLING[tier],
        option: branch,
        gifts,
    })
}

fn hype(n: usize, rng: &mut Random) -> Prize {
    use Gift::*;
    let option = match n {
        5 => rng.below(8),
        10 | 12 | 14 => rng.below(5),
        _ => 0,
    };
    let gifts = match n {
        0 => vec![Gold(1)],
        1 => vec![Item(145)],
        2 => vec![Gold(2)],
        3 => vec![Gold(3)],
        4 => vec![Gold(1), Item(145)],
        5 => vec![Unit([0, 9, 14, 12, 29, 20, 23, 22][option]); if option < 4 { 3 } else { 2 }],
        6 => vec![Gold(2), Item(141), Item(141)],
        7 => vec![Item(146)],
        8 => vec![Component],
        9 => vec![Gold(9)],
        10 | 12 => {
            let mut row = vec![Unit([49, 53, 65, 59, 61][option])];
            if n == 12 {
                row.push(Cost(5));
            }
            row
        }
        11 => vec![Gold(3), Armory(Kind::Component)],
        13 => vec![DupeComponents],
        14 => vec![Item([61, 70, 58, 65, 63][option])],
        15 => vec![Cost(5), Cost(5)],
        16 => vec![Armory(Kind::Artifact)],
        17 => vec![Gold(50)],
        18 => vec![Gold(80), Item(11), Item(11)],
        _ => unreachable!(),
    };
    Prize {
        source: Source::Hype,
        threshold: HYPE[n],
        option,
        gifts,
    }
}

fn high_score(n: usize) -> Prize {
    use Gift::*;
    let gifts = match n {
        0 => vec![Gold(4)],
        1 => vec![Gold(4), Item(146)],
        2 => vec![Cost(5), Cost(4)],
        3 => vec![Item(40)],
        4 => vec![Complete, Item(140), Item(140)],
        5 => vec![Armory(Kind::Artifact)],
        6 => vec![Item(117), Item(115), Item(120), Item(142)],
        7 => vec![Item(147); 9],
        _ => unreachable!(),
    };
    Prize {
        source: Source::Score,
        threshold: SCORE[n],
        option: 0,
        gifts,
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Milestones {
    pub hype: usize,
    pub high_score: usize,
    pub ionic_fights: i32,
    pub exchange: bool,
    pub saved: i32,
    pub cashed: i32,
    pub received: Vec<Prize>,
}
impl Milestones {
    pub fn cross(&mut self, heat: i32, score: i32, ionic: bool, rng: &mut Random) -> Vec<Prize> {
        let mut rewards = vec![];
        while self.hype < HYPE.len() && heat >= HYPE[self.hype] {
            rewards.push(hype(self.hype, rng));
            self.hype += 1;
        }
        while self.high_score < SCORE.len() && score >= SCORE[self.high_score] {
            rewards.push(high_score(self.high_score));
            self.high_score += 1;
        }
        if ionic {
            self.ionic_fights += 1;
            if self.ionic_fights % 2 == 0 {
                let option = rng.below(4);
                rewards.push(Prize {
                    source: Source::Ionic,
                    threshold: self.ionic_fights,
                    option,
                    gifts: vec![Gift::Gold(5), Gift::Item(150 + option as u16)],
                });
            }
        }
        rewards
    }

    pub fn convert(&mut self, purse: &mut i32, redeem: bool, rng: &mut Random) -> Option<Prize> {
        if !self.exchange {
            return None;
        }
        self.exchange = false;
        if !redeem {
            self.saved += 1;
            return None;
        }
        self.cashed += 1;
        let tier = bling_tier(*purse);
        // Assume full conversion. This leaves lifetime earnings intact.
        *purse = 0;
        cashout(tier, rng.below(ROWS[tier]), rng)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_cashout_ranges_and_options_are_addressable() {
        let mut rng = Random::seed(&[3]);
        for (i, n) in BLING.iter().enumerate() {
            assert_eq!(bling_tier(*n), i);
            if i > 0 {
                assert_eq!(bling_tier(n - 1), i - 1);
            }
            for k in 0..ROWS[i] {
                let r = cashout(i, k, &mut rng).unwrap();
                assert_eq!(r.threshold, *n);
                assert!(!r.gifts.is_empty());
            }
            assert!(cashout(i, ROWS[i], &mut rng).is_none());
        }
        assert_eq!(bling_tier(5000), 11);
        assert!(cashout(12, 0, &mut rng).is_none());
    }
    #[test]
    fn crossing_multiple_steps_never_repeats_an_old_reward() {
        let mut rewards = Milestones::default();
        let mut rng = Random::seed(&[67]);
        assert!(rewards.cross(4, 49999, true, &mut rng).is_empty());
        assert_eq!(rewards.cross(200, 125000, false, &mut rng).len(), 8);
        let q = rewards.cross(200, 125000, true, &mut rng);
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].source, Source::Ionic);
        assert!(matches!(
            &q[0].gifts[..],
            [Gift::Gold(5), Gift::Item(150..=153)]
        ));
        assert_eq!(rewards.cross(4000, 1234567, true, &mut rng).len(), 19);
        assert!(rewards.cross(5000, 2234567, false, &mut rng).is_empty());
    }
}
