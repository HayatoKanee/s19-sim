//! Optional numerical hypotheses used by the opening-study runner.
//! Legacy modes follow the Python reference. The calibrated profile adds
//! separately documented numerical corrections. Training uses client-v4.
mod artifacts;
mod augments;
pub(crate) mod benefits;
pub(crate) mod calibrated;
mod choices;
pub use augments::Augment;
pub(crate) use augments::Bonuses;
mod dummies;
mod families;
pub use dummies::{Dummy, StatuePanel};
mod gear;
pub(crate) mod heroes;
mod history;
pub(crate) mod mix;
pub(crate) mod progress;
pub use history::{AugmentHistory, Color, HolderHistory};
pub use progress::Progress;
pub(crate) mod lineup;
mod temporary;
mod timed;
use crate::{
    grid::DIST,
    rules::{Piece, RULES},
    unit::{round, Unit},
};
pub(crate) use choices::SideInputs;
pub use choices::{OpeningChoices, Selection};
pub(crate) use gear::Deployment;
use serde::{Deserialize, Serialize};
pub use timed::GearEvent;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Model {
    #[serde(rename = "client-v4")]
    ClientV4,
    Approach,
    Cadence,
    Calibrated,
}

impl Model {
    pub(crate) fn timed_spells(self) -> bool {
        matches!(self, Self::Cadence | Self::Calibrated)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Gear {
    Adaptive,
    Archangel,
    Belt,
    Bloodthirster,
    Blue,
    Bodyguard,
    Bow,
    Bramble,
    Cloak,
    Crownguard,
    Deathblade,
    Deathcap,
    DragonClaw,
    EdgeOfNight,
    Evenshroud,
    Flail,
    Flickerblades,
    Frontman,
    Gambler,
    Gauntlet,
    GiantSlayer,
    Gloves,
    Gunblade,
    Hand,
    Heartsteel,
    Horn,
    Infinity,
    IonicEmblem,
    IonicSpark,
    Kraken,
    LastWhisper,
    Morello,
    Nashor,
    PromisedVow,
    Quicksilver,
    RadiantEdgeOfNight,
    RadiantHand,
    RadiantShojin,
    RadiantSterak,
    RadiantStoneplate,
    Rageblade,
    RedBuff,
    Rod,
    Shojin,
    Steadfast,
    Sterak,
    Stoneplate,
    Sunfire,
    Swiftstriker,
    Sword,
    Tear,
    Thief,
    Titan,
    Vest,
    Visage,
    VoidStaff,
    Vow,
    Warmog,
    AegisOfDawn,
    AegisOfDusk,
    ArcanistEmblem,
    BeachPopEmblem,
    BlightingJewel,
    CappaJuice,
    ChaliceOfPower,
    ChoreographerEmblem,
    ClassicalEmblem,
    Dawncore,
    DeathsDefiance,
    EternalPact,
    Fishbones,
    ForbiddenIdol,
    GoldCollector,
    HellfireHatchet,
    HitmakerEmblem,
    HorizonFocus,
    Hullcrusher,
    HyperpopEmblem,
    IllbeatsEmblem,
    InfinityForce,
    JazzEmblem,
    JuggernautEmblem,
    KdaEmblem,
    LichBane,
    LightshieldCrest,
    LudensTempest,
    ManagerEmblem,
    Manazane,
    Mittens,
    MogulsMail,
    PentakillEmblem,
    ProdigyEmblem,
    RadiantAdaptive,
    RadiantArchangel,
    RadiantBloodthirster,
    RadiantBlue,
    RadiantBramble,
    RadiantCrownguard,
    RadiantDeathblade,
    RadiantDeathcap,
    RadiantDragonClaw,
    RadiantEvenshroud,
    RadiantFlail,
    RadiantGauntlet,
    RadiantGiantSlayer,
    RadiantGunblade,
    RadiantInfinity,
    RadiantIonicSpark,
    RadiantKraken,
    RadiantLastWhisper,
    RadiantMorello,
    RadiantNashor,
    RadiantQuicksilver,
    RadiantRageblade,
    RadiantRedBuff,
    RadiantSteadfast,
    RadiantSunfire,
    RadiantThief,
    RadiantTitan,
    RadiantVisage,
    RadiantVoidStaff,
    RadiantVow,
    RadiantWarmog,
    RanduinsOmen,
    RapidFirecannon,
    RenegadeEmblem,
    RockEmblem,
    ScrollOfTheBeast,
    SeekersArmguard,
    SilvermereDawn,
    SlayerEmblem,
    StatikkShiv,
    TalismanOfAscension,
    TheIndomitable,
    TitanicHydra,
    TrueDamageEmblem,
    VoidGauntlet,
    WitsEnd,
    ZekesHerald,
    ZhonyasParadox,
    ZzrotPortal,
}

const INSTRUMENT_GROUP: usize = 15;

/// Occupied local cells adjacent to an observed board instrument at deployment.
/// These cells are independent of the equipment slots and the shop collection.
#[derive(Clone, Copy, Default)]
pub struct InstrumentCoverage(u32);

impl InstrumentCoverage {
    pub(crate) fn from_mask(mask: u32) -> Self {
        Self(mask)
    }
    pub fn includes(self, cell: i32) -> bool {
        (0..28).contains(&cell) && self.0 & (1 << cell) != 0
    }

    pub fn from_tiles(team: &[Piece], tiles: &[i32]) -> Result<Self, &'static str> {
        Self::with_gear(team, tiles, &[])
    }
    pub fn with_gear(
        team: &[Piece],
        tiles: &[i32],
        gear: &[Vec<Gear>],
    ) -> Result<Self, &'static str> {
        if tiles.is_empty() {
            return Ok(Self::default());
        }
        if team
            .iter()
            .any(|p| p.0 >= RULES.units.len() || !(0..28).contains(&p.2))
        {
            return Err("invalid unit or local cell");
        }
        let members = lineup::grouped(team, gear, Model::Calibrated)[INSTRUMENT_GROUP];
        if tiles.len() > usize::from(members >= 3) + usize::from(members >= 5) {
            return Err("insufficient distinct members for instrument placement");
        }
        let mut covered = 0;
        for (idx, &tile) in tiles.iter().enumerate() {
            if !(0..28).contains(&tile)
                || tiles[..idx].contains(&tile)
                || team.iter().any(|p| p.2 == tile)
            {
                return Err("expected distinct unoccupied local instrument cells");
            }
            for p in team {
                if DIST[28 + p.2 as usize][28 + tile as usize] == 1 {
                    covered |= 1 << p.2;
                }
            }
        }
        Ok(Self(covered))
    }

    pub(crate) fn apply(self, model: Model, team: &[Piece], units: &mut [Unit]) {
        if self.0 == 0 {
            return;
        }
        let upgraded = model == Model::Calibrated
            && units
                .iter()
                .filter(|u| u.stats().has(INSTRUMENT_GROUP) || u.wears(Gear::BeachPopEmblem))
                .fold(0u128, |m, u| m | (1 << u.key))
                .count_ones()
                >= 5;
        for (p, u) in team.iter().zip(units) {
            if self.0 & (1 << p.2) != 0 {
                u.study.get_or_insert_with(Default::default).instrument =
                    if upgraded { 9 } else { 5 };
                if u.stats().has(INSTRUMENT_GROUP) || u.wears(Gear::BeachPopEmblem) {
                    u.tempo += round(u.stats().speed * if upgraded { 45 } else { 25 });
                }
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct StudyInputs<'a> {
    pub gear_events: &'a [GearEvent],
    pub gear: [&'a [Vec<Gear>]; 2],
    pub augments: [&'a [Augment]; 2],
    pub history: [Option<&'a AugmentHistory>; 2],
    pub gambler_gold: [&'a [u8]; 2],
    pub instruments: [InstrumentCoverage; 2],
    pub choices: [OpeningChoices; 2],
}

#[derive(Default, Clone)]
pub(crate) struct Study {
    pub personal: progress::Personal,
    pub traits: lineup::Traits,
    pub benefits: benefits::Counters,
    pub form: heroes::Form,
    pub artifact: Option<Box<artifacts::ArtifactState>>,
    pub cadence: bool,
    pub stacks: i32,
    pub instrument: i32,
    pub selected: bool,
    pub received: i32,
    pub transformed: bool,
    pub cougar: bool,
    pub nails: Option<Box<[u16; crate::combat::entities::MAX_ACTORS]>>,
    pub stoneplates: i32,
    pub focus_armor: i32,
    pub spell_crit: bool,
    pub items: gear::Effects,
    pub triggers: augments::Triggers,
    pub timers: temporary::Timers,
    pub reduction: i32,
    pub mana_percent: i32,
    pub reserved: i32,
    pub burn: i32,
    pub regen: i32,
    pub locked: i32,
    pub attack_pending: [i32; 2],
    emergency: i32,
    flicker: Option<i32>,
    ceiling: Option<(i32, i32)>,
    pub duo: bool,
    residual: Option<(i128, i128)>,
}

pub(crate) fn overtime(v: i32, bonus: i32, compound: bool) -> i32 {
    if bonus == 0 {
        return v;
    }
    if !compound {
        return crate::unit::mul_div(v, 100 + bonus, 100);
    }
    compounded(i64::from(v), bonus) as i32
}

// Up to fifteen applications within a 45-second battle. Preserve fractional
// attack packets until after mitigation, with no floating point drift.
pub(crate) fn compounded(v: i64, bonus: i32) -> i64 {
    let steps = (bonus / 10) as u32;
    (i128::from(v) * 11i128.pow(steps) / 10i128.pow(steps)) as i64
}

impl Study {
    // Keep the fraction on the recipient even if its resistance changes.
    pub fn points(&mut self, top: i64, bottom: i32) -> i32 {
        if top <= i64::from(bottom) {
            return 1;
        }
        let (a, b) = self.residual.unwrap_or((0, 1));
        let (n, d) = (i128::from(top), i128::from(bottom));
        let (mut x, mut y) = (b, d);
        while y > 0 {
            (x, y) = (y, x % y);
        }
        let whole = n / d;
        // Discard the integer part before scaling. A very long succession of
        // distinct resistances can outgrow an i128 common denominator.
        if b > i128::MAX / (2 * (d / x)) {
            const FIXED: i128 = 1 << 52;
            let f = (a as f64 / b as f64 * FIXED as f64).floor() as i128;
            self.residual = Some((f.min(FIXED - 1), FIXED));
            return self.points(top, bottom);
        }
        let num = a * (d / x) + (n % d) * (b / x);
        let den = b * (d / x);
        self.residual = Some((num % den, den));
        (whole + num / den) as i32
    }
}

impl Unit {
    pub fn equip_opening(&mut self, items: &[Gear], deploy: Deployment) {
        let Deployment {
            cadence,
            flat,
            levels,
            base,
            duo,
            legacy_aura,
            gold,
        } = deploy;
        if !cadence && items.is_empty() {
            return;
        }
        let mut study = Study {
            cadence,
            duo: cadence && duo,
            ..Study::default()
        };
        let s = self.stats();
        if cadence {
            let ceiling = |percent: i32| {
                let scaled = flat * (100 + percent);
                let extra = if self.key == 9 {
                    30 * (scaled - 100 * base).max(0)
                } else {
                    0
                };
                (100 * scaled + extra + 9999) / 10000
            };
            study.ceiling = Some((ceiling(levels.0), ceiling(levels.1)));
        }
        for &item in items {
            study.install(self, item, legacy_aura, gold);
        }
        self.study = Some(Box::new(study));
        // The reference opens the overflow bank before applying each grant.
        // Counter units reset only their current meter after this phase.
        let horn_cost = 130 * i32::from(self.wears(Gear::Horn));
        let cap = std::mem::replace(&mut self.cap, s.cap + horn_cost);
        for grant in items.iter().map(|g| g.start()).filter(|&n| n > 0) {
            self.gain(grant * 100, 0);
        }
        self.cap = cap + horn_cost;
        if matches!(self.key, 55 | 92) {
            self.mana = 0;
            self.frac = 0;
        }
    }
    pub fn opening_effects(&mut self, tick: i32) {
        self.scale_items();
        let Some(study) = &mut self.study else { return };
        if study.instrument > 0 && tick % 12 == 0 {
            let mana = study.instrument;
            self.heal(self.max * 2 / 100, tick);
            if self.stats().has(INSTRUMENT_GROUP) || self.wears(Gear::BeachPopEmblem) {
                self.gain(mana * 100, tick);
            }
        }
    }

    pub fn hand_drain(&self) -> i32 {
        if self.hp * 2 >= self.max {
            0
        } else if self.wears(Gear::RadiantHand) {
            25
        } else if self.wears(Gear::Hand) {
            12
        } else {
            0
        }
    }

    pub fn enable_study(&mut self) {
        if let Some(study) = &self.study {
            if let Some((before, after)) = study.ceiling {
                self.max = before;
                self.hp = before;
                self.growth = after - before;
                self.charge = self.opening_charge();
            }
            self.regen += i32::from(study.duo);
            if study.glass() > 0 {
                self.hp = self.max * 80 / 100;
                self.amp += study.glass();
            }
            if study.items.has(Gear::Crownguard) || study.items.has(Gear::RadiantCrownguard) {
                let pct = if study.items.has(Gear::RadiantCrownguard) {
                    30
                } else {
                    20
                };
                let shield = self.shield_amount(self.max * pct / 100);
                self.shield += shield;
                self.study.as_mut().unwrap().items.temporary = shield;
            }
            self.scale_items();
        }
    }
    pub(crate) fn selected(&self) -> bool {
        self.study.as_ref().is_some_and(|s| s.selected)
    }
    pub(crate) fn received(&self, amount: i32) -> i32 {
        let bonus = self.study.as_ref().map_or(0, |s| s.received);
        (i64::from(amount) * i64::from(self.sustain) * i64::from(100 + bonus) / 10000) as i32
    }
    pub fn cadence(&self) -> bool {
        self.study.as_ref().is_some_and(|s| s.cadence)
    }
    pub fn opening_charge(&self) -> i32 {
        match self.key {
            3 => 400 - self.tempo / 2,
            20 => 260,
            _ => 280,
        }
    }
    pub fn stack_flicker(&mut self) {
        let step = self.stats().speed * 4;
        if let Some(n) = self.study.as_mut().and_then(|s| s.flicker.as_mut()) {
            self.tempo += round(step * (*n + 1)) - round(step * *n);
            *n += 1;
            if *n % 3 == 0 {
                self.power += 2;
                self.bonus += 2;
            }
        }
    }
    pub fn cadence_cast(&mut self, t: i32) {
        let duration = match self.key {
            9 => 10,
            18 => 4,
            32 => 9,
            13 => {
                self.stack_flicker();
                let n = self.casts;
                (12 * n + 4) / 5 - (12 * (n - 1) + 4) / 5
            }
            _ => 0,
        };
        if duration > 0 {
            self.lock = t + duration;
            self.action_lock = self.lock;
        }
        match self.key {
            3 => self.charge += round(self.tempo * 50),
            18 => self.charge = (self.charge - self.tempo).max(0),
            20 if self.casts == 1 && self.attacks == 0 => self.charge = 0,
            _ => (),
        }
        if self.lock > t && self.mana > 0 {
            self.study.as_mut().unwrap().locked = std::mem::take(&mut self.mana);
        }
    }
    pub fn emergency(&mut self, lost: i32, t: i32, grouped: bool) {
        if self.hp == 0 || self.hp * 5 > 2 * self.max {
            return;
        }
        let Some(s) = &mut self.study else {
            return;
        };
        if s.emergency == 0 {
            return;
        }
        let count = if s.cadence {
            i32::from((self.hp + lost) * 5 > 2 * self.max)
        } else {
            s.emergency
        };
        if count == 0 {
            return;
        }
        s.emergency -= count;
        let radiant = s.items.has(Gear::RadiantVow);
        let divisor = if radiant { 20_000 } else { 50_000 };
        let shield = count * (self.max * self.sustain * (100 + s.received) / divisor);
        self.shield += shield;
        s.reserved += shield;
        self.grant(count * if radiant { 3000 } else { 1500 }, t, false, grouped);
    }
    pub fn start_study_tick(&mut self, t: i32) {
        if let Some(s) = &mut self.study {
            if s.locked > 0 && t >= self.lock && self.hp > 0 {
                self.mana = self.cap.min(self.mana + std::mem::take(&mut s.locked));
            }
        }
    }
    pub fn end_study_tick(&mut self, t: i32) {
        if let Some(s) = &mut self.study {
            let grants = std::mem::take(&mut s.attack_pending);
            if self.hp > 0 {
                for mana in grants {
                    if mana > 0 {
                        self.gain(mana, t);
                    }
                }
            }
            if self.casts == 0
                && self.attacks == 0
                && (self.target.is_none() || self.action == "move")
            {
                self.charge = self.opening_charge();
            }
        }
    }
}
