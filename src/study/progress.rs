//! Only tracked effects with known opening state appear in the progress
//! output. Cells are immutable deployment identifiers within their own team.
use crate::unit::Unit;
use serde::Serialize;

#[derive(Clone)]
pub(crate) struct Virus {
    pub owner: usize,
    pub next: i32,
    pub until: i32,
    pub step: i32,
    pub total: i32,
}

#[derive(Default, Clone)]
pub(crate) struct Personal {
    pub mix_gold: i32,
    pub tour_restored: Option<i32>,
    pub dummy_damage: i32,
    pub virus: Option<Virus>,
    pub intervals: u16,
    pub contract: bool,
    pub durability: i32,
    pub received: Option<i32>,
    pub unstoppable: bool,
    pub heat: [i32; 2],
    pub colors: Vec<super::Color>,
    pub rain_end: i32,
    pub swords: i32,
    pub violin: bool,
    pub discs: Vec<i32>,
    pub disc_owner: Option<usize>,
    pub next_disc: i32,
    pub untargetable: std::ops::Range<i32>,
    pub mounted: bool,
    pub heal_until: i32,
    pub mace_at: i32,
    pub mace: bool,
    pub finishers: u128,
    pub painted: bool,
    pub blue_notes: u16,
    pub inspiration_hits: u16,
    pub inspiration_bonus: i32,
    pub ribbons: u16,
    pub sword_takedowns: u16,
    pub fame: Option<u16>,
    pub gold: u16,
    pub earned: u16,
    pub protected: Option<usize>,
    pub berserk: bool,
    pub rage_until: i32,
    pub marks: u128,
}

#[derive(Serialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ArtifactIncome {
    pub gambler: u16,
    pub collector: u16,
    pub mail: u16,
}
impl ArtifactIncome {
    pub fn total(self) -> i32 {
        i32::from(self.gambler) + i32::from(self.collector) + i32::from(self.mail)
    }
}

#[derive(Serialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artifact_gold: Option<ArtifactIncome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hats: Option<u16>,
    pub unit: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ribbon_kills: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sword_takedowns: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fame: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gold_earned: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spent_beats: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intervals: Option<u16>,
}

impl Unit {
    pub(crate) fn progress(&self, i: usize) -> Option<Progress> {
        let personal = &self.study.as_ref()?.personal;
        let mut row = Progress {
            unit: i,
            intervals: (personal.intervals > 0).then_some(personal.intervals),
            ..Default::default()
        };
        if let Some(a) = self.artifact() {
            use super::Gear::*;
            if self.wears(MogulsMail) || self.wears(Gambler) || self.wears(GoldCollector) {
                row.artifact_gold = Some(a.income);
            }
            if self.wears(CappaJuice) {
                row.hats = Some(if self.hp == 0 { a.hats * 4 / 5 } else { a.hats });
            }
        }
        match self.key {
            7 => row.ribbon_kills = Some(personal.ribbons),
            20 if personal.fame.is_some() => {
                row.fame = personal.fame;
                row.gold_earned = Some(personal.earned);
            }
            27 if !personal.colors.is_empty() => row.gold_earned = Some(personal.earned),
            48 => row.sword_takedowns = Some(personal.sword_takedowns),
            92 => row.spent_beats = Some(self.study.as_ref()?.timers.used as u16),
            _ if row.intervals.is_some() || row.hats.is_some() || row.artifact_gold.is_some() => (),
            _ => return None,
        }
        Some(row)
    }
    pub(crate) fn berserk(&mut self, t: i32, refresh: bool) {
        if self.key != 47 || self.hp <= 0 {
            return;
        }
        let s = &mut self.study.get_or_insert_with(Default::default).personal;
        if !s.berserk {
            if refresh {
                return;
            }
            let health = [300, 500, 800][self.tier];
            self.max += health;
            self.hp += health;
            self.bonus += 100;
            s.berserk = true;
        } else if !refresh {
            return;
        }
        s.rage_until = t + 24;
    }
    pub(crate) fn progress_cast(&mut self, t: i32) {
        match self.key {
            20 => {
                let Some(s) = self.study.as_mut() else {
                    return;
                };
                let personal = &mut s.personal;
                if let Some(fame) = personal.fame.as_mut() {
                    if *fame >= 175 {
                        personal.earned += 1;
                    } else {
                        *fame = (*fame + 3 + personal.gold.min(70) / 10).min(175);
                    }
                }
            }
            47 => self.berserk(t, true),
            _ => (),
        }
    }
}
