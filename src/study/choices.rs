//! Recorded choices for the offline study. A badge alone says nothing
//! about which holder, mix or shop purchases were actually selected.
use super::{lineup::Band, Gear, Model};
use crate::rules::{counts, Piece, RULES};

const HEART: usize = 6;
const MIX: usize = 18;

#[derive(Clone, Copy, Default)]
pub struct Selection<'a> {
    pub first: Option<usize>,
    pub second: Option<usize>,
    pub guest: bool,
    pub big_solo: bool,
    pub health_db: u8,
    pub band: &'a [u8],
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct OpeningChoices {
    pub(crate) guests: u128,
    pub(super) player: u8,
    pub(super) b_side: bool,
    pub(super) spotlight: Option<i32>,
    pub(crate) idol: Option<i32>,
    pub(crate) copies: u32,
    selected: u128,
    emblem_members: u128,
    pub(crate) feature: Band,
    solo: bool,
    pub(super) mix: bool,
    band: i32,
}

impl Selection<'_> {
    pub fn checked(self, team: &[Piece], model: Model) -> Result<OpeningChoices, &'static str> {
        self.checked_with_gear(team, &[], model)
    }

    pub fn checked_with_gear(
        self,
        team: &[Piece],
        gear: &[Vec<Gear>],
        model: Model,
    ) -> Result<OpeningChoices, &'static str> {
        self.checked_with_band(team, gear, model, None)
    }

    pub fn checked_with_band(
        mut self,
        team: &[Piece],
        gear: &[Vec<Gear>],
        model: Model,
        feature: Option<Band>,
    ) -> Result<OpeningChoices, &'static str> {
        if self.guest && feature.is_some() {
            return Err("choose either heart_guest or guest_band, not both");
        }
        let feature = if self.guest {
            Band::Heartsteel
        } else {
            feature.unwrap_or_default()
        };
        self.guest = feature == Band::Heartsteel;
        if !gear.is_empty() && gear.len() != team.len() {
            return Err("expected one loadout per unit");
        }
        if team.iter().any(|p| p.0 >= RULES.units.len()) {
            return Err("unknown unit in opening choices");
        }
        let advanced = feature.group().is_some()
            || self.second.is_some()
            || !self.band.is_empty()
            || self.first.is_some_and(|k| k != 9);
        if advanced && model != Model::Calibrated {
            return Err("these observed choices require the calibrated model");
        }
        let groups = super::lineup::grouped(team, gear, model);
        if self.health_db != 0 && (self.health_db != 10 || groups[MIX] != 2) {
            return Err("only the 10 dB health preset with two distinct members is measured");
        }
        if feature.group().is_some() && team.iter().filter(|p| p.0 == 93).count() != 1 {
            return Err("expected one guest performer on the board");
        }
        let mut emblems = 0u128;
        if model == Model::Calibrated {
            for (piece, items) in team.iter().zip(gear) {
                let key = piece.0;
                if items.contains(&Gear::Heartsteel)
                    && !RULES.units[key].has(HEART)
                    && !(key == 93 && self.guest)
                {
                    emblems |= 1 << key;
                }
            }
        }
        let count = counts(team)[HEART] + usize::from(self.guest) + emblems.count_ones() as usize;
        if (self.first.is_some() && count < 3)
            || (self.second.is_some() && (self.first.is_none() || count < 5))
        {
            return Err("the first and second selections need three and five distinct members");
        }
        // Historical probes only model one holder below the second tier.
        if self.big_solo && (self.first.is_none() || (count >= 5 && model != Model::Calibrated)) {
            return Err("big_solo needs a selected member and calibrated at five or more");
        }
        let mut selected = 0u128;
        for key in [self.first, self.second].into_iter().flatten() {
            if !RULES.units.get(key).is_some_and(|u| {
                u.has(HEART) || (key == 93 && self.guest) || emblems & (1 << key) != 0
            }) || team.iter().filter(|p| p.0 == key).count() != 1
                || selected & (1 << key) != 0
            {
                return Err("expected distinct, present, unambiguous selected members");
            }
            selected |= 1 << key;
        }
        let mut tiers = 0u8;
        for &v in self.band {
            if !(1..=5).contains(&v) || tiers & (1 << v) != 0 {
                return Err("expected distinct shop rarities 1 through 5");
            }
            tiers |= 1 << v;
        }
        let band = if team.iter().any(|p| p.0 == 43) {
            tiers.count_ones() as i32
        } else {
            0
        };
        Ok(OpeningChoices {
            guests: 0,
            player: 0,
            b_side: false,
            spotlight: None,
            idol: None,
            copies: 0,
            selected,
            emblem_members: emblems,
            feature,
            solo: self.big_solo,
            mix: self.health_db == 10,
            band,
        })
    }
}

impl OpeningChoices {
    pub fn with_collab(mut self, index: Option<usize>, model: Model) -> Result<Self, &'static str> {
        if let Some(i) = index {
            if model != Model::Calibrated {
                return Err("a lobby collaboration requires calibrated");
            }
            self.guests =
                crate::season::quests::guest_mask(i).ok_or("expected collaboration 0..39")?;
        }
        Ok(self)
    }
    pub fn with_true_side(
        mut self,
        team: &[Piece],
        gear: &[Vec<Gear>],
        model: Model,
        side_b: Option<bool>,
    ) -> Result<Self, &'static str> {
        if let Some(b) = side_b {
            if model != Model::Calibrated || self.feature.grouped(team, gear, model)[7] < 3 {
                return Err(
                    "A/B selection requires three distinct True Damage members and calibrated",
                );
            }
            self.b_side = b;
        }
        Ok(self)
    }

    pub fn has_idol(self) -> bool {
        self.idol.is_some()
    }
    pub fn with_idol(
        mut self,
        team: &[Piece],
        gear: &[Vec<Gear>],
        model: Model,
        cell: Option<i32>,
    ) -> Result<Self, &'static str> {
        if let Some(p) = cell {
            if model != Model::Calibrated
                || !(0..28).contains(&p)
                || self.copies & (1 << p) != 0
                || team.iter().any(|u| u.2 == p)
                || super::lineup::grouped(team, gear, model)[13] < 3
            {
                return Err("idol requires an empty tile and three distinct Rock units");
            }
            self.idol = Some(p);
        }
        Ok(self)
    }
    pub fn with_copies(
        mut self,
        team: &[Piece],
        cells: &[i32],
        model: Model,
    ) -> Result<Self, &'static str> {
        if cells.is_empty() {
            return Ok(self);
        }
        let stars = team
            .iter()
            .filter(|p| p.0 == 91)
            .map(|p| p.1)
            .max()
            .unwrap_or(0);
        if model != Model::Calibrated || stars == 0 || cells.len() > if stars >= 3 { 9 } else { 2 }
        {
            return Err("copies require a calibrated bearer and at most two or nine placements");
        }
        for &p in cells {
            if !(0..28).contains(&p)
                || team.iter().any(|v| v.2 == p)
                || self.idol == Some(p)
                || self.copies & (1 << p) != 0
            {
                return Err("copies require distinct unoccupied team cells");
            }
            self.copies |= 1 << p;
        }
        Ok(self)
    }
    pub fn modifiers(
        mut self,
        team: &[Piece],
        gear: &[Vec<Gear>],
        model: Model,
        player: u8,
        spotlight: Option<i32>,
    ) -> Result<Self, &'static str> {
        if player == 0 && spotlight.is_none() {
            return Ok(self);
        }
        if player > 11 || model != Model::Calibrated {
            return Err("expected a calibrated player level through 11 or a spotlight cell");
        }
        if let Some(p) = spotlight {
            if !team.iter().any(|u| u.2 == p) || super::lineup::grouped(team, gear, model)[24] < 2 {
                return Err("spotlight requires an occupied cell and two distinct managers");
            }
        }
        self.player = player;
        self.spotlight = spotlight;
        Ok(self)
    }

    pub(crate) fn selected(self, key: usize) -> bool {
        self.selected & (1 << key) != 0
    }

    pub(crate) fn is_emblem(self, key: usize) -> bool {
        self.emblem_members & (1 << key) != 0
    }

    /// 19.1C uses +125% at up to three fielded members. Count individual
    /// pieces for this condition, distinct keys for the trait breakpoints.
    pub(crate) fn small_squad(self, team: &[Piece], inputs: &SideInputs<'_>) -> i32 {
        if inputs.model != Model::Calibrated
            || !inputs.augments.contains(&super::Augment::SmallSquad)
        {
            return 0;
        }
        let count = team
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                RULES.units[p.0].has(HEART)
                    || (self.heart_guest() && p.0 == 93)
                    || inputs
                        .gear
                        .get(*i)
                        .is_some_and(|tags| tags.contains(&Gear::Heartsteel))
            })
            .count();
        125 * i32::from((1..=3).contains(&count))
    }

    pub(crate) fn heart_guest(self) -> bool {
        self.feature == Band::Heartsteel
    }
    pub(crate) fn weight(self, key: usize, count: usize, wearing: bool) -> i32 {
        // Treat both sources as additive percentages of each active bonus.
        let extra = 150 * i32::from(self.selected(key) && self.solo);
        if count + usize::from(self.heart_guest()) + self.emblem_members.count_ones() as usize >= 7
            && (RULES.units[key].has(HEART) || (self.heart_guest() && key == 93) || wearing)
        {
            220 + extra
        } else {
            100 + extra
        }
    }

    pub(crate) fn health(self, key: usize) -> i32 {
        if !self.mix {
            0
        } else if RULES.units[key].has(MIX) {
            16
        } else {
            8
        }
    }

    pub(crate) fn power(self, key: usize) -> i32 {
        self.band * if key == 43 { 6 } else { 3 }
    }

    pub(crate) fn apply(self, unit: &mut crate::unit::Unit, weight: i32) {
        if unit.key == 93 && self.feature.group().is_some() {
            unit.study
                .get_or_insert_with(Default::default)
                .traits
                .feature = self.feature;
        }
        let selected = self.selected(unit.key);
        if selected || self.heart_guest() {
            let study = unit.study.get_or_insert_with(Default::default);
            study.selected = selected;
            if self.heart_guest() {
                study.received += 5 * weight / 100;
            }
            if selected {
                match unit.key {
                    41 => {
                        unit.armor += 25;
                        unit.resist += 25;
                    }
                    93 if self.heart_guest() => unit.regen += [2, 2, 30][unit.tier],
                    _ => (),
                }
            }
        }
    }

    // The reference compares the ordered tags of choice effects followed by
    // regular items to orient otherwise symmetric random streams.
    pub(crate) fn signature(
        self,
        key: usize,
        instrument: bool,
        items: &[Gear],
    ) -> Vec<&'static str> {
        let mut tags = Vec::new();
        if let (93, Some(tag)) = (
            key,
            match self.feature {
                Band::IonicSpark => Some("feature_ionic"),
                Band::Pentakill => Some("feature_pentakill"),
                Band::TrueDamage => Some("feature_true"),
                Band::Kda => Some("feature_kda"),
                _ => None,
            },
        ) {
            tags.push(tag);
        }
        if self.b_side {
            tags.push("track_b");
        }
        if instrument {
            tags.push("instrument");
        }
        if self.mix {
            tags.push("health_mix");
        }
        if self.selected(key) {
            tags.push(if self.solo {
                "solo_health_bias"
            } else {
                "health_bias"
            });
        }
        tags.extend(items.iter().map(|g| g.tag()));
        tags
    }
}

pub(crate) struct SideInputs<'a> {
    pub model: super::Model,
    pub choices: OpeningChoices,
    pub gear: &'a [Vec<Gear>],
    pub augments: &'a [super::Augment],
    pub history: Option<&'a super::AugmentHistory>,
    pub gambler_gold: &'a [u8],
}
