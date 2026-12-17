//! All thresholds are relative to taking the card. Clock advances are
//! independent of the number of decisions made in a planning phase.
use super::{armory::Kind, catalog::card, quests::Counters};
use serde::{Deserialize, Serialize};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Gift {
    Item(u16),   // equipment audit id
    Unit(usize), // roster index
    TwoStar(usize),
    Cost(i32),
    Pair(i32),
    Triple(i32),
    DifferentUnits(i32, u8),
    Member(usize),
    Armory(Kind),
    Craft(u16),
    Gold(i32),
    Xp(i32),
    Component,
    Complete,
    Emblem,
    Radiant,
    Artifact,
    Boost,
    Distinct,
    DupeComponents,
    TankItem,
    Pack,
    Mushrooms,
    Coin,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Clock {
    Now,
    Level(usize),
    Low(i32),
    Round(u16),
    Pvp(u16),
    EveryPvp(u16),
    EveryRound(u16),
    Win(u16),
    Loss(u16),
    Swift(i32),
    Attacks(i32),
    Physical(i32),
    Taken(i32),
    Mana(i32),
    PerMana(i32),
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Delivery {
    pub at: Clock,
    pub gifts: Vec<Gift>,
}

#[derive(Default, Clone, Copy, Serialize)]
pub struct Track {
    pub id: u16,
    pub rounds: u16,
    pub pvp: u16,
    pub wins: u16,
    pub losses: u16,
    pub physical: i32,
    pub taken: i32,
    pub attacks: i32,
    pub swift: i32,
    pub mana: i32,
    pub claimed_low: bool,
    pub key: Option<usize>,
    pub count: u16,
    pub remaining: u16,
}
impl Track {
    pub fn selected(id: u16) -> Self {
        Self {
            id,
            ..Self::default()
        }
    }
    pub fn battle(
        &mut self,
        delta: Counters,
        pvp: Option<bool>,
        hp: i32,
        out: &mut Vec<(u16, Gift)>,
    ) {
        let before = *self;
        self.rounds += 1;
        if let Some(won) = pvp {
            self.pvp += 1;
            self.wins += u16::from(won);
            self.losses += u16::from(!won)
        }
        self.physical += delta.physical;
        self.taken += delta.taken;
        self.attacks += delta.attacks;
        self.swift += delta.swift;
        self.mana += delta.mana;
        use Clock::*;
        for effect in &card(self.id).unwrap().schedule {
            let n = match effect.at {
                Now | Level(_) => continue,
                Low(m) if hp <= m && !self.claimed_low => {
                    self.claimed_low = true;
                    1
                }
                Low(_) => 0,
                Round(m) => i32::from(self.rounds == m),
                Pvp(m) => i32::from(self.pvp == m && pvp.is_some()),
                EveryRound(m) => i32::from(self.rounds.is_multiple_of(m)),
                EveryPvp(m) => i32::from(self.pvp.is_multiple_of(m) && pvp.is_some()),
                Win(m) => i32::from(self.wins == m && pvp == Some(true)),
                Loss(m) => i32::from(self.losses == m && pvp == Some(false)),
                Swift(m) => i32::from(before.swift < m && self.swift >= m),
                Attacks(m) => i32::from(before.attacks < m && self.attacks >= m),
                Physical(m) => i32::from(before.physical < m && self.physical >= m),
                Taken(m) => i32::from(before.taken < m && self.taken >= m),
                Mana(m) => i32::from(before.mana < m && self.mana >= m),
                PerMana(m) => self.mana / m - before.mana / m,
            };
            for _ in 0..n {
                out.extend(effect.gifts.iter().map(|&g| (self.id, g)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thresholds_remember_their_own_pick_and_fire_once_even_with_overshoot() {
        let mut recurring = Track::selected(60);
        let mut delivery = Track::selected(55);
        let mut upgrade = Track::selected(309);
        let mut threshold = Track::selected(208);
        let mut out = vec![];
        let c = Counters {
            mana: 5500,
            attacks: 1014,
            ..Default::default()
        };
        recurring.battle(c, None, 100, &mut out);
        assert_eq!(out, [(60, Gift::Component); 2]);
        out.clear();
        for won in [Some(true), None, Some(false), None] {
            delivery.battle(c, won, 100, &mut out)
        }
        assert!(out.is_empty());
        delivery.battle(c, Some(true), 100, &mut out);
        delivery.battle(c, None, 100, &mut out);
        assert_eq!(out, [(55, Gift::Item(5))]);
        out.clear();
        for _ in 0..3 {
            upgrade.battle(c, Some(true), 100, &mut out)
        }
        assert_eq!(out, [(309, Gift::Item(1)); 2]);
        out.clear();
        for hp in [37, 35, 41, 34, 10] {
            threshold.battle(c, Some(true), hp, &mut out)
        }
        assert_eq!(out.len(), 5);
    }
}
