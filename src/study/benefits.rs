//! Deployment effects of observed combat augments. Selection, permanent
//! counters and a unit's visible equipment are distinct inputs.
use super::{
    heroes::Heroes, lineup::Lineup, Augment, Augment::*, AugmentHistory, Gear, Model,
    OpeningChoices,
};
use crate::{
    grid::DIST,
    rules::{Piece, Role, Stats, RULES},
    unit::{round, Unit},
};

pub(crate) fn cooking_target(team: &[Piece], source: usize) -> Option<usize> {
    team.iter()
        .enumerate()
        .filter(|(k, _)| *k != source)
        .min_by_key(|(_, p)| (DIST[28 + team[source].2 as usize][28 + p.2 as usize], p.2))
        .map(|(k, _)| k)
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Counters {
    pub reduction: i32,
    pub barrier: i32,
    pub blessing: i32,
    pub charges: i32,
    pub charge_cd: i32,
    pub flight: i32,
    pub low: bool,
    pub stronger_spot: bool,
    pub amplified_staff: bool,
    pub festival: bool,
}
#[derive(Default)]
pub(crate) struct Grants {
    pub flat: i32,
    pub percent: i32,
    ad: i32,
    ap: i32,
    speed: i32,
    amp: i32,
    protection: i32,
    regeneration: i32,
    vamp: i32,
    crit: usize,
    crit_damage: i32,
    spell_sources: i32,
    pub state: Counters,
}

pub(crate) struct Roster<'a> {
    selected: &'a [Augment],
    team: &'a [Piece],
    gear: &'a [Vec<Gear>],
    history: &'a AugmentHistory,
    groups: Vec<u32>,
    counts: [usize; 27],
    choices: OpeningChoices,
    pub jazz: bool,
    pub management: bool,
}
impl<'a> Roster<'a> {
    pub fn new(
        team: &'a [Piece],
        gear: &'a [Vec<Gear>],
        selected: &'a [Augment],
        history: &'a AugmentHistory,
        choices: OpeningChoices,
        heroes: Heroes,
        counts: [usize; 27],
    ) -> Option<Self> {
        if !history.solo_leveling
            && history.roll_health.is_none()
            && !selected
                .iter()
                .any(|a| a.calibrated_only() && a.hero_key().is_none() && *a != SmallSquad)
        {
            return None;
        }
        let groups = team
            .iter()
            .enumerate()
            .map(|(i, p)| {
                heroes.groups(
                    i,
                    p.0,
                    gear.get(i).map_or(&[], Vec::as_slice),
                    Model::Calibrated,
                ) | choices.feature.bits(p.0)
            })
            .collect();
        Some(Self {
            selected,
            team,
            gear,
            history,
            groups,
            counts,
            choices,
            jazz: selected.contains(&DigOnThis),
            management: selected
                .iter()
                .any(|a| matches!(a, StakeholderManagement | StakeholderManagementPlus)),
        })
    }
    pub fn lineup(&self, mut v: Lineup, cell: i32) -> Lineup {
        if self.management && self.history.extra_spots.contains(&cell) {
            v.spotlight = Some(cell);
        }
        v
    }
    fn isolated(&self, i: usize) -> bool {
        let near = |n: usize| {
            self.team
                .iter()
                .enumerate()
                .filter(move |(k, _)| {
                    DIST[28 + self.team[n].2 as usize][28 + self.team[*k].2 as usize] == 1
                })
                .map(|(k, _)| k)
        };
        let mut adjacent = near(i);
        let Some(j) = adjacent.next() else {
            return false;
        };
        adjacent.next().is_none() && near(j).count() == 1
    }
    fn same_band(&self) -> bool {
        // Distinct activated bands only, not combat roles. For K/DA, count
        // the best copy of each singer rather than all deployed copies.
        let mut stars = [0usize; 94];
        for (p, bits) in self.team.iter().zip(&self.groups) {
            if bits & (1 << 10) != 0 {
                stars[p.0] = stars[p.0].max(p.1);
            }
        }
        let n = [
            (0, 3),
            (2, 3),
            (4, 2),
            (6, 3),
            (7, 3),
            (9, 2),
            (13, 3),
            (15, 3),
            (18, 2),
            (19, 2),
            (20, 2),
            (23, 2),
            (25, 1),
            (26, 2),
        ]
        .into_iter()
        .filter(|&(g, min)| self.counts[g] >= min)
        .count();
        n + usize::from(stars.iter().sum::<usize>() >= 3) >= 2
    }
    fn bonus(&self, i: usize, s: &Stats, items: &[Gear]) -> Grants {
        let mut b = Grants::default();
        let piece = &self.team[i];
        let key = piece.0;
        let cell = piece.2;
        let h = self.history;
        b.flat += i32::from(h.roll_health.unwrap_or(0));
        if h.solo_leveling && self.team.len() == 1 {
            b.both(50);
            b.flat += 525;
            b.speed += 150;
            b.crit += 10;
            b.amp += 30;
            b.vamp += 20;
            b.state.reduction += 20;
        }
        let empty = super::HolderHistory::default();
        let seen = h.units.iter().find(|u| u.cell == cell).unwrap_or(&empty);
        let member = |g: usize| self.groups[i] & (1 << g) != 0;
        let carrying = |g| items.iter().filter(|&&x| x == g).count() as i32;
        let badges = || items.iter().filter(|x| x.group().is_some()).count() as i32;
        let front = || self.team.iter().filter(|p| p.2 < 7).count() as i32;
        for &tag in self.selected {
            match tag {
                EarlyLearnings => b.both(
                    (3 + i32::from(h.pvp_rounds.unwrap_or(0))) * if s.cost == 1 { 2 } else { 1 },
                ),
                CritRune | CritRunePlus => b.crit += 1,
                NoScoutNoPivot => {
                    b.both(i32::from(seen.fights));
                    b.percent += i32::from(seen.fights);
                }
                RockAllNite if member(13) => {
                    b.both(10);
                    b.state.festival = true;
                }
                SeraphimsStaff if items.contains(&Gear::Archangel) => {
                    b.state.amplified_staff = true
                }
                Urf => {
                    b.speed += 20 * badges();
                    b.regeneration += 3 * badges();
                }
                GiantAndMighty => {
                    b.flat += 225;
                    b.percent += 10;
                }
                SwordOverflow => b.speed += 4 * carrying(Gear::Sword),
                WandOverflow => b.speed += 5 * carrying(Gear::Rod),
                BeltOverflow => b.flat += 85 * carrying(Gear::Belt),
                SoloPlate
                    if items.contains(&Gear::Stoneplate)
                        && self.team.iter().filter(|p| p.2 / 7 == cell / 7).count() == 1 =>
                {
                    b.percent += 17
                }
                GildedSteel
                    if (1..=4).contains(&s.cost)
                        && self.team.iter().any(|p| RULES.units[p.0].cost == 5) =>
                {
                    b.state.reduction += 8
                }
                GatheringStorm if member(2) => b.flat += 8 * i32::from(h.executions.unwrap_or(0)),
                ForeverBurningBrighter if member(0) => {
                    b.both(5 + i32::from(h.gifts.unwrap_or(0) / 50))
                }
                DeadlierCaps => {
                    b.regeneration += carrying(Gear::Deathcap);
                    b.ap += i32::from(seen.cap_takedowns);
                }
                DeadlierBlades => b.ad += i32::from(seen.blade_takedowns),
                StakeholderManagement | StakeholderManagementPlus
                    if member(24)
                        && self.counts[24] >= 2
                        && (self.choices.spotlight == Some(cell)
                            || h.extra_spots.contains(&cell)) =>
                {
                    b.percent += 10;
                    b.state.stronger_spot = true;
                }
                DoubleTrouble if self.team.iter().filter(|x| x.0 == key).count() == 2 => {
                    b.both(30);
                    b.protection += 30;
                }
                LateGameScaling if s.cost == 5 => {
                    b.percent += 12;
                    b.speed += 12;
                }
                PainIntoPassion if member(7) && !self.choices.b_side => {
                    let n = i32::from(h.bling.unwrap_or(0) / 30);
                    b.flat += 10 * n;
                    b.speed += n;
                }
                HoldTheLine if cell >= 14 => b.both(11 * front()),
                RunningWild if h.running_wild.contains(&cell) => b.flat += 30,
                TheGoldenDragon if items.contains(&Gear::MogulsMail) => {
                    b.state.reduction += 15;
                    b.flat += 600;
                }
                CookingPot => {
                    b.flat += 70 * i32::from(seen.cooking_grants);
                    if !h.cooking_applied {
                        for (j, loadout) in self.gear.iter().enumerate() {
                            if loadout.iter().any(|g| {
                                matches!(
                                    g.group(),
                                    Some(0..=2 | 4..=6 | 8 | 10 | 12 | 13 | 15..=18 | 21 | 23)
                                )
                            }) && cooking_target(self.team, j) == Some(i)
                            {
                                b.flat += 70;
                            }
                        }
                    }
                }
                ComebackStory => {
                    let diff = i32::from(h.lost_health.unwrap_or(0));
                    b.flat += 4 * diff;
                    b.speed += round(diff * 40);
                }
                BattleOfTheBands if self.same_band() => b.both(18),
                BodyguardTraining => b.protection += 15 + 2 * i32::from(self.choices.player),
                Flexible => {
                    b.flat += 18
                        * self
                            .gear
                            .iter()
                            .flatten()
                            .filter(|g| g.group().is_some())
                            .count() as i32
                }
                StrangeDuet | StrangeDuetIi | StrangeDuetIii if self.isolated(i) => {
                    let (guard, damage) = match tag {
                        StrangeDuet => (3, 5),
                        StrangeDuetIi => (5, 8),
                        _ => (8, 14),
                    };
                    b.state.reduction += guard;
                    b.amp += damage;
                }
                LegionOfThrees if s.cost == 3 || badges() != 0 => {
                    b.flat += 150;
                    b.speed += 12;
                }
                ItsMeBaby if cell == 27 => {
                    b.amp += 15;
                    b.speed += 15;
                }
                TwinGuardians if cell < 7 && front() == 2 => {
                    b.flat += 100;
                    b.protection += 35;
                }
                WeStickTogether if h.shared_trait.is_some_and(|g| member(g as usize)) => {
                    b.speed += 25
                }
                Fourcing => {
                    if let Some((k, _)) = self
                        .team
                        .iter()
                        .enumerate()
                        .find(|(_, p)| Some(p.2) == h.four_cost_cell)
                    {
                        b.flat += 100 * self.gear.get(k).map_or(0, Vec::len) as i32;
                    }
                }
                SweetTreats => b.flat += 16 * self.gear.iter().map(Vec::len).sum::<usize>() as i32,
                InvestmentStrategy | InvestmentStrategyIi => {
                    b.flat += i32::from(h.interest.unwrap_or(0))
                        * if tag == InvestmentStrategy { 8 } else { 10 }
                }
                HeartOfSteel => b.flat += 18 * i32::from(seen.heart_intervals),
                CelestialBlessing | CelestialBlessingIi | CelestialBlessingIii => {
                    let (drain, limit) = match tag {
                        CelestialBlessing => (12, 200),
                        CelestialBlessingIi => (18, 400),
                        _ => (25, 1000),
                    };
                    b.vamp += drain;
                    b.state.blessing += limit;
                }
                MakeshiftArmor | MakeshiftArmorIi if items.is_empty() => {
                    b.protection += if tag == MakeshiftArmor { 30 } else { 50 }
                }
                CyberneticUplink if !items.is_empty() => {
                    b.flat += 100;
                    b.regeneration += 2;
                }
                CyberneticImplants if !items.is_empty() => {
                    b.flat += 100;
                    b.ad += 15;
                }
                FighterFlight | FighterFlightIi
                    if matches!(s.role, Role::Fighter | Role::Assassin) =>
                {
                    let speed = if tag == FighterFlight { 10 } else { 18 };
                    b.speed += speed;
                    b.state.flight += speed;
                }
                JeweledLotus | JeweledLotusIi => {
                    b.spell_sources += 1;
                    b.crit += if tag == JeweledLotus { 15 } else { 25 };
                    b.crit_damage += 10 * i32::from(tag == JeweledLotusIi);
                }
                Verticality | VerticalityIi | VerticalityIii => {
                    let n = self
                        .groups
                        .iter()
                        .enumerate()
                        .filter(|(k, g)| *k != i && (**g & self.groups[i]) != 0)
                        .count() as i32;
                    let (power, guard) = match tag {
                        Verticality => (100, 150),
                        VerticalityIi => (200, 200),
                        _ => (350, 300),
                    };
                    b.both(round(n * power));
                    b.protection += round(n * guard);
                }
                FindYourCenter if cell == 3 => {
                    b.amp += 15;
                    b.percent += 25;
                }
                _ => {}
            }
        }
        b
    }
}
impl Grants {
    fn both(&mut self, n: i32) {
        self.ad += n;
        self.ap += n;
    }
    pub fn for_unit(roster: &Option<Roster<'_>>, index: usize, s: &Stats, items: &[Gear]) -> Self {
        roster
            .as_ref()
            .map_or_else(Self::default, |r| r.bonus(index, s, items))
    }
    pub fn apply(&self, u: &mut Unit) {
        u.armor += self.protection;
        u.resist += self.protection;
        u.tempo += round(u.stats().speed * self.speed);
        u.bonus += self.ad;
        u.power += self.ap;
        u.regen += self.regeneration;
        u.amp += self.amp;
        u.crit += self.crit;
        u.vamp += self.vamp;
        if self.spell_sources > 0 || self.state != Counters::default() {
            let s = u.study.get_or_insert_with(Default::default);
            s.benefits = self.state;
            if self.spell_sources > 0 {
                s.items.crit_extra +=
                    self.crit_damage + 10 * (self.spell_sources - 1 + i32::from(s.spell_crit));
                s.spell_crit = true;
            }
        }
    }
}
