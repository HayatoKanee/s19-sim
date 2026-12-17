//! Recorded opening items. Allocation and lookups are confined to the study.
//! A component's flat health precedes team scaling. Opening mana comes last.
use super::{Gear, Study};
use crate::{
    rules::Role,
    unit::{round, Unit},
};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};

pub(crate) struct Deployment {
    pub cadence: bool,
    pub flat: i32,
    pub levels: (i32, i32),
    pub base: i32,
    pub duo: bool,
    pub legacy_aura: Option<i32>,
    pub gold: u8,
}

#[cfg(test)]
mod stat_tests;

#[derive(Default, Deserialize)]
#[cfg_attr(test, derive(serde::Serialize))]
#[serde(default, deny_unknown_fields)]
struct Bonus {
    hp: i32,
    armor: i32,
    resist: i32,
    speed: i32,
    power: i32,
    attack: i32,
    crit: usize,
    amp: i32,
    regen: i32,
    vamp: i32,
    start: i32,
    mana_gain_percent: i32,
    mana_on_hit: i32,
    durability: i32,
    missing_hp_regen: i32,
    burn_seconds: i32,
}

static TABLE: LazyLock<BTreeMap<Gear, (&'static str, Bonus)>> = LazyLock::new(|| {
    let data: BTreeMap<&'static str, Bonus> =
        serde_json::from_str(include_str!("gear.data")).expect("opening item data");
    let extended: BTreeMap<&'static str, Bonus> =
        serde_json::from_str(include_str!("extended.data")).expect("extended opening item data");
    assert_eq!(data.len() + extended.len(), Gear::COUNT);
    let entries: BTreeMap<_, _> = data
        .into_iter()
        .chain(extended)
        .map(|(tag, stats)| {
            let key = Gear::deserialize(
                serde::de::value::StrDeserializer::<serde::de::value::Error>::new(tag),
            )
            .expect("unknown opening item");
            (key, (tag, stats))
        })
        .collect();
    assert_eq!(entries.len(), Gear::COUNT);
    entries
});

impl Gear {
    pub(super) fn tag(self) -> &'static str {
        TABLE[&self].0
    }
    pub(super) fn start(self) -> i32 {
        TABLE[&self].1.start
    }
    pub(crate) fn health(self) -> i32 {
        TABLE[&self].1.hp
    }

    pub(crate) fn health_pct(self) -> i32 {
        match self {
            Self::TheIndomitable => 15,
            Self::RadiantWarmog => 36,
            Self::RadiantDragonClaw => 28,
            Self::RadiantSunfire => 16,
            Self::RadiantBramble => 12,
            Self::Warmog => 18,
            Self::DragonClaw | Self::Bramble => 6,
            Self::Sunfire => 8,
            _ => 0,
        }
    }

    pub fn conflicts(self, other: Self) -> bool {
        use Gear::*;
        if (self.extended() || other.extended())
            && (self.ordinary() == Some(other)
                || other.ordinary() == Some(self)
                || matches!(
                    (self, other),
                    (PromisedVow, RadiantVow) | (RadiantVow, PromisedVow)
                ))
        {
            return true;
        }
        if self == other {
            return !matches!(self, Stoneplate | Vow | PromisedVow);
        }
        matches!(
            (self, other),
            (Vow | PromisedVow, Vow | PromisedVow)
                | (Hand | RadiantHand, Hand | RadiantHand)
                | (Sterak | RadiantSterak, Sterak | RadiantSterak)
                | (
                    EdgeOfNight | RadiantEdgeOfNight,
                    EdgeOfNight | RadiantEdgeOfNight
                )
        )
    }
}

#[derive(Default, Clone)]
pub(crate) struct Effects {
    flags: [u64; Gear::COUNT.div_ceil(64)],
    pub radiant_burn: Option<(i32, usize)>,
    pub mana_on_hit: i32,
    pub steadfast: i32,
    pub visage: i32,
    pub(super) crit_extra: i32,
    hand_bonus: i32,
    kraken: i32,
    half_ad: i32,
    titan: i32,
    next_frontman: i32,
    pub flail: i32,
    expires: i32,
    bonus_ap: i32,
    bonus_ad: i32,
    pub temporary: i32,
    pub retaliate: i32,
    pub initial: i32,
    pub decaying: i32,
    pub decay_begin: i32,
    pub decay_ticks: i32,
}

impl Effects {
    pub fn remove(&mut self, item: Gear) {
        self.flags[item as usize / 64] &= !(1 << (item as usize % 64));
    }
    pub fn has(&self, item: Gear) -> bool {
        self.flags[item as usize / 64] & (1 << (item as usize % 64)) != 0
    }
}

impl Study {
    pub(super) fn remove_component(&mut self, u: &mut Unit, part: Gear) {
        debug_assert!(part.component());
        let base = &TABLE[&part].1;
        self.items.remove(part);
        u.power -= base.power;
        u.regen -= base.regen;
        u.tempo -= round(u.stats().speed * base.speed);
        u.armor -= base.armor;
        u.resist -= base.resist;
        u.bonus -= base.attack;
        u.crit -= base.crit;
        // Health is independently scaled with the roster in the timed study.
    }

    pub(super) fn install(&mut self, u: &mut Unit, item: Gear, legacy_aura: Option<i32>, gold: u8) {
        use Gear::*;
        let b = &TABLE[&item].1;
        self.add_artifact(item);
        self.items.flags[item as usize / 64] |= 1 << (item as usize % 64);
        u.vamp += b.vamp;
        u.armor += b.armor;
        u.resist += b.resist;
        u.crit += b.crit;
        let speed = b.speed
            + if item == Gambler {
                i32::from(gold.min(30))
            } else {
                0
            };
        u.tempo += round(u.stats().speed * speed);
        u.bonus += b.attack;
        u.power += b.power;
        u.amp += b.amp;
        u.regen += b.regen;
        match item {
            Steadfast | RadiantSteadfast => self.items.steadfast += b.durability,
            Visage | RadiantVisage => self.items.visage += b.durability,
            VoidGauntlet => debug_assert_eq!(b.durability, 10),
            _ => debug_assert_eq!(b.durability, 0),
        }
        self.mana_percent += b.mana_gain_percent;
        self.items.mana_on_hit += b.mana_on_hit;
        self.burn = self.burn.max(4 * b.burn_seconds);
        self.regen = self.regen.max(b.missing_hp_regen);
        match item {
            Hand | RadiantHand => {
                self.items.hand_bonus = b.attack;
                u.bonus += b.attack;
                u.power += b.power;
                u.vamp += if item == Hand { 12 } else { 25 };
            }
            Infinity | Gauntlet | RadiantInfinity | RadiantGauntlet => {
                self.items.crit_extra += 10 * i32::from(self.spell_crit);
                self.spell_crit = true;
            }
            Stoneplate => self.stoneplates += 1,
            RadiantStoneplate => self.stoneplates += 2,
            Rageblade => self.stacks = u.stats().speed,
            Vow | PromisedVow | RadiantVow => self.emergency += 1,
            Flickerblades => self.flicker = Some(0),
            RadiantAdaptive if matches!(u.stats().role, Role::Tank | Role::Fighter) => {
                u.armor += 80;
                u.resist += 80;
            }
            RadiantAdaptive => {
                u.power += 35;
                u.bonus += 35;
            }
            RadiantCrownguard => self.received += 50,
            RadiantEvenshroud => {
                u.armor += 50;
                u.resist += 50;
            }
            RadiantRageblade => self.stacks = u.stats().speed,
            Adaptive if matches!(u.stats().role, Role::Tank | Role::Fighter) => {
                u.armor += 30;
                u.resist += 30;
            }
            Adaptive => {
                u.power += 10;
                u.bonus += 10;
            }
            Bodyguard => {
                if let Some(aura) = legacy_aura {
                    u.convert_defenses(aura);
                }
            }
            Frontman => self.items.next_frontman = 20,
            // The extra two mana are a legacy one-star measurement only.
            Horn => self.items.mana_on_hit += 2,
            Bloodthirster => u.vamp += 20,
            Gunblade => u.vamp += 15,
            Crownguard => self.received += 20,
            Evenshroud => {
                u.armor += 15;
                u.resist += 15;
            }
            _ => (),
        }
    }
}

impl Unit {
    pub(crate) fn convert_defenses(&mut self, excluded_aura: i32) {
        self.bonus += (self.armor - excluded_aura) / 5;
        self.power += (self.resist - excluded_aura) / 5;
    }

    pub(crate) fn wears(&self, item: Gear) -> bool {
        self.study.as_ref().is_some_and(|s| s.items.has(item))
    }

    pub(crate) fn on_hit_mana(&self) -> i32 {
        self.study.as_ref().map_or(0, |s| s.items.mana_on_hit)
    }

    pub(crate) fn crit_percent(&self) -> i32 {
        140 + self.study.as_ref().map_or(0, |s| s.items.crit_extra)
    }

    pub(crate) fn susceptible(&self, now: i32) -> bool {
        !self.overtime_immune
            && self.study.as_ref().is_none_or(|s| {
                !s.personal.unstoppable
                    && s.items.titan < 25
                    && !s.items.has(Gear::TheIndomitable)
                    && !s.items.has(Gear::JuggernautEmblem)
                    && !s.items.has(Gear::SilvermereDawn)
                    && !self.phased(now)
                    && (now >= 72 || !s.items.has(Gear::Quicksilver))
                    && (now > 180 || !s.items.has(Gear::RadiantQuicksilver))
            })
    }

    pub(crate) fn stack_titan(&mut self) {
        if self.hp == 0 {
            return;
        }
        let Some(s) = &mut self.study else { return };
        let radiant = s.items.has(Gear::RadiantTitan);
        if !(s.items.has(Gear::Titan) || radiant) || s.items.titan == 25 {
            return;
        }
        s.items.titan += 1;
        self.power += if radiant { 4 } else { 2 };
        self.bonus += if radiant { 4 } else { 2 };
        if s.items.titan == 25 {
            let extra = self.max * if radiant { 30 } else { 15 } / 100;
            self.hp += extra;
            self.max += extra;
            self.stun = 0;
            self.slow = 0;
        }
    }

    /// Two units per percentage point. Keep the remaining half point
    /// alongside the whole stat so mixed attacks and spells use the same AD.
    pub(crate) fn ad_x2(&self) -> i32 {
        2 * (100 + self.bonus) + self.study.as_ref().map_or(0, |s| s.items.half_ad)
    }

    pub(crate) fn legacy_attack_pct(&self) -> i32 {
        100 + self.bonus + self.study.as_ref().map_or(0, |s| s.items.kraken * 7 / 2)
    }

    pub(crate) fn stack_kraken(&mut self, calibrated: bool) {
        let speed = self.stats().speed;
        let Some(s) = &mut self.study else { return };
        let g = &mut s.items;
        let radiant = g.has(Gear::RadiantKraken);
        if g.kraken == 15 || !(radiant || g.has(Gear::Kraken)) {
            return;
        }
        g.kraken += 1;
        if calibrated {
            let added = g.half_ad + if radiant { 14 } else { 7 };
            self.bonus += added / 2;
            g.half_ad = added % 2;
        }
        if g.kraken == 15 {
            self.tempo += round(speed * if radiant { 30 } else { 15 });
        }
    }

    pub(crate) fn attack_effects(&mut self, t: i32, critical: bool) -> bool {
        let Some(s) = &mut self.study else {
            return false;
        };
        let g = &mut s.items;
        if critical && (g.has(Gear::Flail) || g.has(Gear::RadiantFlail)) {
            g.flail = (g.flail + 1).min(4);
            g.expires = t + 20;
        }
        let strike = g.next_frontman > 0 && t >= g.next_frontman;
        if strike {
            g.next_frontman = t + 20;
        }
        self.stack_flicker();
        self.stack_titan();
        strike
    }

    pub(crate) fn item_tick(&mut self, t: i32) {
        if let Some(s) = &mut self.study {
            let g = &mut s.items;
            if t >= 32 {
                self.shield -= std::mem::take(&mut g.temporary);
            }
            if g.decaying > 0 && self.hp > 0 {
                let elapsed = t - g.decay_begin;
                let delta =
                    g.initial * elapsed / g.decay_ticks - g.initial * (elapsed - 1) / g.decay_ticks;
                let lost = g.decaying.min(delta);
                self.shield -= lost;
                g.decaying -= lost;
            }
            if t >= g.expires {
                g.flail = 0;
            }
        }
        if self.hp == 0 {
            return;
        }
        if t % 8 == 0 && self.wears(Gear::RadiantDragonClaw) {
            self.heal(self.max / 20, t);
        }
        if t % 20 == 0 && self.wears(Gear::RadiantArchangel) {
            self.power += 40;
        }
        if t % 4 == 0 && self.wears(Gear::RadiantQuicksilver) {
            self.tempo += round(self.stats().speed * 6);
        }
        if t == 80 && self.wears(Gear::RadiantEvenshroud) {
            self.armor -= 50;
            self.resist -= 50;
        }
        if t % 8 == 0 && self.wears(Gear::DragonClaw) {
            self.heal(self.max / 40, t);
        }
        if t % 20 == 0 && self.wears(Gear::Archangel) {
            self.power += 20;
        }
        if t % 4 == 0 && self.wears(Gear::Quicksilver) {
            self.tempo += round(self.stats().speed * 3);
        }
        if t == 60 && self.wears(Gear::Evenshroud) {
            self.armor -= 15;
            self.resist -= 15;
        }
    }

    pub(crate) fn scale_items(&mut self) {
        let Some(s) = &mut self.study else { return };
        let g = &mut s.items;
        if g.has(Gear::Hand) || g.has(Gear::RadiantHand) {
            let next = if 2 * self.hp <= self.max {
                0
            } else if g.has(Gear::Hand) {
                18
            } else {
                35
            };
            self.power += next - g.hand_bonus;
            self.bonus += next - g.hand_bonus;
            g.hand_bonus = next;
        }
        if g.has(Gear::Deathcap) || g.has(Gear::RadiantDeathcap) {
            self.power -= g.bonus_ap;
            g.bonus_ap = (self.power - 100).max(0)
                * if g.has(Gear::RadiantDeathcap) { 30 } else { 15 }
                / 100;
            self.power += g.bonus_ap;
        }
        if g.has(Gear::Deathblade) || g.has(Gear::RadiantDeathblade) {
            self.bonus -= g.bonus_ad;
            g.bonus_ad = (2 * self.bonus + g.half_ad).max(0)
                * if g.has(Gear::RadiantDeathblade) {
                    30
                } else {
                    15
                }
                / 200;
            self.bonus += g.bonus_ad;
        }
    }
}
