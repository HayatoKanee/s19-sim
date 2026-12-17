//! Alternate 19.1C stat sheets are applied *before* equipment and auras.
//! This is a per-copy selection. Never replace the global roster entry.
use super::{Augment, Gear, Model};
use crate::rules::{Piece, Role, Stats, RULES};
use crate::unit::Unit;
use std::{cmp::Reverse, sync::LazyLock};

struct Panel {
    key: usize,
    role: Role,
    health: [i32; 4],
    ad: [i32; 4],
    speed: i32,
    defense: i32,
    reach: i32,
    start: i32,
    cap: i32,
}
const PANELS: [Panel; 7] = include!("hero_panels.data");
static SHEETS: LazyLock<Vec<Stats>> = LazyLock::new(|| {
    PANELS
        .iter()
        .map(|p| {
            let mut s = RULES.units[p.key].clone();
            s.role = p.role;
            s.hp = p.health;
            s.ad.copy_from_slice(&p.ad[..3]);
            s.speed = p.speed;
            s.armor = p.defense;
            s.resist = p.defense;
            s.reach = p.reach;
            s.start = p.start;
            s.cap = p.cap;
            s.physical = matches!(p.key, 8 | 9 | 29);
            if p.key == 8 {
                s.groups &= !(1 << 13);
            }
            // The mount replaces the long tank shield channel.
            if p.key == 15 {
                s.mana_lock = 4;
            }
            s
        })
        .collect()
});

pub(crate) fn sheet(key: usize) -> &'static Stats {
    &SHEETS[PANELS
        .iter()
        .position(|s| s.key == key)
        .expect("hero panel")]
}
pub(crate) fn fourth(key: usize) -> i32 {
    PANELS
        .iter()
        .find(|s| s.key == key)
        .expect("hero attack")
        .ad[3]
}

impl Augment {
    pub fn hero_key(self) -> Option<usize> {
        use Augment::*;
        Some(match self {
            BiteMarks => 0,
            HesElectric => 4,
            DancinNPrancin => 6,
            AxeCrescendo => 8,
            PunchLine => 9,
            TibbersICantSeeTheStage => 15,
            LifeguardOnDuty => 29,
            _ => return None,
        })
    }
    pub fn validate_forms(
        team: &[Piece],
        gear: &[Vec<Gear>],
        selected: &[Self],
        model: Model,
        idol: bool,
    ) -> Result<(), &'static str> {
        if model != Model::Calibrated && selected.iter().any(|x| x.hero_key().is_some()) {
            return Err("hero augments require calibrated");
        }
        let heroes = Heroes::new(team, gear, selected, model);
        for (i, p) in team.iter().enumerate() {
            if p.1 == 4
                && RULES.units[p.0].hp[3] == 0
                && !model.fourth_sheet(p.0)
                && !heroes.active(i)
            {
                return Err("the selected copy has no fourth-star panel");
            }
        }
        if idol && heroes.counts(team, gear, model)[13] < 3 {
            return Err("the selected hero does not activate Rock");
        }
        Ok(())
    }
}

// In a tie use the local cell, never the incoming vector order. The order
// of the first two criteria is provisional for mixed-cost loadouts.
#[derive(Default, Copy, Clone)]
pub(crate) struct Heroes(u32);
impl Heroes {
    pub fn new(team: &[Piece], gear: &[Vec<Gear>], selected: &[Augment], model: Model) -> Self {
        if model != Model::Calibrated {
            return Self::default();
        }
        let mut bits = 0;
        for key in selected.iter().filter_map(|a| a.hero_key()) {
            if let Some((i, _)) = team
                .iter()
                .enumerate()
                .filter(|(_, p)| p.0 == key)
                .max_by_key(|(i, p)| (p.1, gear.get(*i).map_or(0, Vec::len), Reverse(p.2)))
            {
                bits |= 1u32 << i;
            }
        }
        Self(bits)
    }
    pub fn active(self, index: usize) -> bool {
        self.0 & (1 << index) != 0
    }
    pub fn groups(self, i: usize, key: usize, items: &[Gear], model: Model) -> u32 {
        let bits = super::lineup::membership(key, items, model);
        if key == 8 && self.active(i) && !items.contains(&Gear::RockEmblem) {
            bits & !(1 << 13)
        } else {
            bits
        }
    }
    pub fn counts(self, team: &[Piece], gear: &[Vec<Gear>], model: Model) -> [usize; 27] {
        let mut counts = super::lineup::grouped(team, gear, model);
        if self.0 != 0
            && team.iter().any(|u| u.0 == 8)
            && !team.iter().enumerate().any(|(i, u)| {
                u.0 == 8
                    && self.groups(i, 8, gear.get(i).map_or(&[], Vec::as_slice), model) & (1 << 13)
                        != 0
            })
        {
            counts[13] -= 1;
        }
        counts
    }
}

#[derive(Clone, Default)]
pub(crate) struct Form {
    pub axes: i32,
    pub mounted: Option<usize>,
    pub resting: bool,
    pub lightning: i32,
    pub dust: Vec<(usize, i32)>,
    pub dragon: Option<i32>,
}

impl Unit {
    pub(crate) fn change_form(&mut self) {
        let z = self.tier;
        if self.key != 61 || self.hp <= 0 || self.hp * 100 > self.max * [70, 70, 95][z] {
            return;
        }
        let f = &mut self.study.get_or_insert_with(Default::default).form;
        if f.dragon.is_some() {
            return;
        }
        f.dragon = Some(self.attacks);
        let increase = [250, 450, 3000][z];
        self.max += increase;
        self.hp += increase;
        self.tempo += crate::unit::round(self.stats().speed * [150, 150, 250][z]);
        self.cap = (self.cap - 10).max(1);
        self.mana = self.mana.min(self.cap);
    }
    pub(crate) fn dragon_splash(&self) -> bool {
        self.key == 61
            && self
                .study
                .as_ref()
                .and_then(|s| s.form.dragon)
                .is_some_and(|at| self.attacks > at && (self.attacks - at) % 3 == 0)
    }
}
