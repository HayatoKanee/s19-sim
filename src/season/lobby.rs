//! Explicit options for the numerical season experiment. The default game
//! keeps the original action space, entropy streams and legacy trace format.
use super::{
    catalog::{card, Tier, CARDS},
    draft::valid_size,
    odds::{loot, table},
    quests::COLLABS,
};
use crate::rng::Random;
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Plan {
    pub picks: [Option<u16>; 3],
    pub rolls: Vec<super::windfalls::Roll>,
    pub packs: [Option<usize>; 3],
    pub chaos: Option<super::windfalls::Chaos>,
    pub egg: Option<u8>,
    pub bonus_gold: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bonus_augment: Option<u16>,
    pub mix: Option<[u8; 4]>,
    pub signature_cell: Option<i32>,
    pub tour_sequence: Option<u8>,
    pub heart_guest: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guest_band: Option<crate::combat::Band>,
    pub b_side: bool,
    pub bias: [Option<usize>; 2],
    pub spotlight: Option<i32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra_spots: Vec<i32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub instruments: Vec<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub statue_panel: Option<crate::combat::StatuePanel>,
}
/// The trace's experiment ID selects the transition rules. Unversioned
/// standalone *options* start a new game with the current profile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Profile {
    #[serde(rename = "season-19.1c")]
    PerSeatV1,
    #[default]
    #[serde(rename = "season-19.1c-v2")]
    SharedOrbsV2,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub profile: Profile,
    pub sampling: super::sampling::Sampling,
    pub collab: Option<usize>,
    pub encounter: Option<u16>,
    pub tiers: Option<[Tier; 3]>,
    pub seats: Vec<Plan>,
    pub slots: Vec<usize>,
    pub draft_rows: Vec<Option<u16>>,
    pub loot_rows: Vec<Option<u16>>,
    pub beat_drop_row: Option<u16>,
    /// Index 0 is stage 2. Missing values use the lobby draw.
    pub gold_subscription: Vec<Option<i32>>,
    pub scuttle_waves: Vec<Vec<super::scuttle::Panel>>,
}

impl Plan {
    pub(crate) fn extra(&self) -> Option<u16> {
        self.bonus_augment.or(self.bonus_gold)
    }
    fn includes(&self, id: u16) -> bool {
        self.picks.contains(&Some(id)) || self.extra() == Some(id)
    }
    /// Tiers belong to the lobby. Loans and upgrades alter exactly one
    /// subsequent pick for their owner, including when obtained as a reward.
    pub(crate) fn agrees(&self, tiers: [Option<Tier>; 3]) -> bool {
        let mut shift: Option<super::requirements::Shift> = None;
        for (i, &visible) in tiers.iter().enumerate() {
            let tier = match (shift.take(), visible) {
                (Some(change), Some(t)) => {
                    let Some(next) = change.apply(t) else {
                        return false;
                    };
                    Some(next)
                }
                (_, base) => base,
            };
            let Some(id) = self.picks[i] else { continue };
            let Ok(c) = card(id) else {
                return false;
            };
            if tier.is_some_and(|t| t != c.tier) {
                return false;
            }
            shift = c.shift();
            if c.grants_tier().is_some() {
                if let Some(b) = self.extra().and_then(|k| card(k).ok()) {
                    shift = b.shift();
                }
            }
        }
        true
    }
}

impl Config {
    pub fn tables() -> Self {
        Self {
            sampling: super::sampling::Sampling::Tables,
            ..Self::default()
        }
    }

    pub fn draw(&self, seed: i64) -> Result<Option<super::sampling::Draw>, &'static str> {
        self.check()?;
        if self.sampling == super::sampling::Sampling::Tables {
            super::sampling::draw(self, seed).map(Some)
        } else {
            Ok(None)
        }
    }

    pub fn check(&self) -> Result<(), &'static str> {
        if self.collab.is_some_and(|i| i >= COLLABS.len()) || self.seats.len() > 8 {
            return Err("expected collaboration 0..39 and up to eight seats");
        }
        if self.slots.len() > 7 || self.draft_rows.len() > 7 || self.loot_rows.len() > 4 {
            return Err("too many stage settings");
        }
        for stage in 2..=8 {
            if !valid_size(stage, self.size(stage)) {
                return Err("invalid carousel size");
            }
            if let Some(Some(row)) = self.draft_rows.get(stage - 2) {
                table(match stage {
                    2..=4 => "carousel_2_4",
                    5 => "carousel_5",
                    _ => "carousel_6",
                })?
                .observed(*row)?;
            }
        }
        for (j, &r) in self.loot_rows.iter().enumerate() {
            if r.is_some() {
                loot(j + 1, r, &mut Random::seed(&[0]))?;
            }
        }
        if let Some(id) = self.encounter {
            table("encounter")?.observed(id)?;
        }
        super::scuttle::validate(self.encounter, &self.scuttle_waves)?;
        super::encounters::check_gold(self.encounter, &self.gold_subscription)?;
        if let Some(r) = self.beat_drop_row {
            table("beat_drop")?.observed(r)?;
            if self.encounter != Some(8) {
                return Err("a recorded beat drop requires encounter 8");
            }
        }
        for p in &self.seats {
            if p.statue_panel.is_some_and(|s| !s.valid()) {
                return Err("invalid recorded statue panel");
            }
            if p.heart_guest && p.guest_band.is_some() {
                return Err("choose either heart_guest or guest_band, not both");
            }
            if p.instruments.len() > 2
                || p.instruments
                    .iter()
                    .enumerate()
                    .any(|(i, v)| !(0..28).contains(v) || p.instruments[..i].contains(v))
            {
                return Err("expected up to two distinct local instrument cells");
            }
            if p.extra_spots.len() > 2
                || p.extra_spots.iter().enumerate().any(|(i, v)| {
                    !(0..28).contains(v)
                        || Some(*v) == p.spotlight
                        || p.extra_spots[..i].contains(v)
                })
            {
                return Err("expected up to two distinct extra spotlight cells");
            }
            if p.spotlight.is_some_and(|i| !(0..28).contains(&i))
                || p.bias.iter().flatten().any(|&k| k >= 94)
                || p.bias[1].is_some() && (p.bias[0].is_none() || p.bias[0] == p.bias[1])
            {
                return Err("invalid spotlight cell or selected members");
            }
            if p.mix
                .is_some_and(|v| v.iter().any(|&x| x > 10) || v.iter().sum::<u8>() > 18)
            {
                return Err("invalid mixer levels");
            }
            if p.bonus_gold.is_some() && p.bonus_augment.is_some()
                || p.extra().is_some()
                    && !p
                        .picks
                        .iter()
                        .flatten()
                        .any(|&id| card(id).is_ok_and(|c| c.grants_tier().is_some()))
            {
                return Err("one matching bonus card source required");
            }
            if p.tour_sequence
                .is_some_and(|k| !(1..=5).contains(&k) || !p.includes(152))
                || p.signature_cell
                    .is_some_and(|x| !(0..28).contains(&x) || !(p.includes(146) || p.includes(147)))
            {
                return Err("invalid observed tour sequence or signature cell");
            }
            if p.bonus_gold.is_some() && p.picks[1] != Some(178) {
                return Err("bonus gold requires pick 178");
            }
            if p.chaos.is_some() && !p.includes(97)
                || p.egg.is_some_and(|r| {
                    !(1..=8).contains(&r)
                        || (!p.includes(116) && p.chaos != Some(super::windfalls::Chaos::Egg))
                })
            {
                return Err("unmatched or invalid recorded prize");
            }
            for (i, row) in p.packs.iter().enumerate() {
                if row.is_some_and(|r| {
                    r == 0 || r > super::packs::rows(i + 2).len() || !p.includes(190)
                }) {
                    return Err("invalid observed booster for stage or pick");
                }
            }
            for (index, r) in p.rolls.iter().enumerate() {
                r.prize()?;
                if !p.includes(r.id)
                    || p.rolls[..index]
                        .iter()
                        .any(|x| x.id == r.id && x.stage == r.stage)
                {
                    return Err("dice require a matching recorded pick and unique stage");
                }
            }
            if !p.agrees(std::array::from_fn(|n| self.tier(2 + n))) {
                return Err("observed augment tiers conflict with the seat's one-round shift");
            }
            let mut owned = vec![];
            for (j, &pick) in p.picks.iter().enumerate() {
                if let Some(id) = pick {
                    let c = card(id)?;
                    if !c.eligible(j + 2, &owned, true) {
                        return Err(
                            "observed augment is excluded or offered at the wrong stage or tier",
                        );
                    }
                    owned.push(id);
                    if let Some(tier) = c.grants_tier() {
                        if let Some(extra) = p.extra() {
                            let a = card(extra)?;
                            if a.tier != tier
                                || a.grants_tier().is_some()
                                || !a.eligible(j + 2, &owned, true)
                            {
                                return Err("invalid supplied bonus augment");
                            }
                            owned.push(extra);
                        }
                    }
                }
            }
        }
        Ok(())
    }
    pub fn tier(&self, stage: usize) -> Option<Tier> {
        if !(2..=4).contains(&stage) {
            return None;
        }
        super::encounters::tier(self.encounter, stage).or_else(|| self.tiers.map(|t| t[stage - 2]))
    }
    pub fn size(&self, stage: usize) -> usize {
        self.slots
            .get(stage.saturating_sub(2))
            .copied()
            .unwrap_or(9)
    }
    pub fn plan(&self, seat: usize) -> Plan {
        self.seats.get(seat).cloned().unwrap_or_default()
    }
}

/// A supplied pick is locked. Unspecified slots come from a filtered pool
/// only if the tier is known. This is a uniform policy over supported cards.
#[derive(Default, Debug, Serialize)]
pub struct Offers {
    pub visible: Vec<u16>,
    pub replaced: [bool; 3],
    pub bonus_refresh: [bool; 3],
    #[serde(skip)]
    pool: Vec<u16>,
}
impl Offers {
    pub fn new(
        stage: usize,
        recorded: Option<u16>,
        tier: Option<Tier>,
        owned: &[u16],
        rng: &mut Random,
    ) -> Self {
        Self::for_encounter(stage, recorded, tier, owned, None, rng)
    }
    pub fn for_encounter(
        stage: usize,
        recorded: Option<u16>,
        tier: Option<Tier>,
        owned: &[u16],
        encounter: Option<u16>,
        rng: &mut Random,
    ) -> Self {
        Self::for_position(stage, recorded, tier, owned, encounter, None, rng)
    }
    pub(crate) fn for_position(
        stage: usize,
        recorded: Option<u16>,
        tier: Option<Tier>,
        owned: &[u16],
        encounter: Option<u16>,
        position: Option<&super::requirements::Position>,
        rng: &mut Random,
    ) -> Self {
        if let Some(id) = recorded {
            return Self {
                visible: vec![id],
                ..Default::default()
            };
        }
        let Some(tier) = tier else {
            return Self::default();
        };
        let mut pool = CARDS
            .iter()
            .filter(|a| a.tier == tier && a.can_offer(stage, owned, encounter, position))
            .map(|a| a.id)
            .collect::<Vec<_>>();
        rng.shuffle(&mut pool);
        let visible = pool.drain(..pool.len().min(3)).collect();
        Self {
            visible,
            pool,
            ..Default::default()
        }
    }
    pub fn replaceable(&self, slot: usize) -> bool {
        slot < self.visible.len()
            && (!self.replaced[slot] || self.bonus_refresh[slot])
            && !self.pool.is_empty()
    }
    pub fn replace(&mut self, slot: usize) -> Result<(), &'static str> {
        if !self.replaceable(slot) {
            return Err("no refresh remaining for that slot");
        }
        if self.replaced[slot] {
            self.bonus_refresh[slot] = false;
        } else {
            self.replaced[slot] = true;
        }
        self.visible[slot] = self.pool.pop().unwrap();
        Ok(())
    }
}
