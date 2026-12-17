//! Damage at contact. Keep source amplification, team resistance reduction,
//! attacker-only penetration, durability, and flat block separate. Shields
//! and HP caps are handled after this step in hits.rs.
use super::{overtime, Contact, Gear, Hit, Model, Role, Trigger, Unit};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum School {
    #[default]
    Physical,
    Magic,
    True,
}

/// Keep sources separate so a counterfactual need not replay combat or
/// invent a second set of health bars. Each nonzero percentage is applied once.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct DurabilitySources {
    pub trait_bonus: i32,
    #[serde(skip)]
    pub trait_bonus_fraction_1e4: i32,
    pub role: i32,
    pub heartsteel: i32,
    pub steadfast: i32,
    pub visage: i32,
    pub bramble: i32,
    pub ability: i32,
    #[serde(skip_serializing_if = "is_zero")]
    pub artifact: i32,
    #[serde(skip_serializing_if = "is_zero")]
    pub ensemble: i32,
    #[serde(skip_serializing_if = "is_zero")]
    pub augment: i32,
}

fn is_zero(v: &i32) -> bool {
    *v == 0
}
impl DurabilitySources {
    fn values(self) -> [i32; 10] {
        [
            self.trait_bonus,
            self.role,
            self.heartsteel,
            self.steadfast,
            self.visage,
            self.bramble,
            self.ability,
            self.artifact,
            self.ensemble,
            self.augment,
        ]
    }

    /// Alternative formula for a single hit, with the original inputs held
    /// fixed. i128 keeps all applicable factors exact until the display.
    fn multiplied(self, raw: i32, remainder: i32, effective: i32, flat: i32) -> i32 {
        let mut top = i128::from(raw) * 1_000_000 + i128::from(remainder);
        let mut bottom = 1_000_000 + i128::from(effective);
        for (i, pct) in self.values().into_iter().enumerate() {
            let fraction = if i == 0 {
                self.trait_bonus_fraction_1e4
            } else {
                0
            };
            if fraction != 0 {
                top *= i128::from((100 - pct) * 10_000 - fraction);
                bottom *= 1_000_000;
            } else if pct != 0 {
                top *= i128::from(100 - pct);
                bottom *= 100;
            }
        }
        (top / bottom - i128::from(flat)).max(1) as i32
    }
}

/// Collected only when a caller explicitly requests a numerical breakdown.
/// Indices refer to deployment order, left team followed by right.
#[derive(Debug, Serialize)]
pub struct DamageRecord {
    #[serde(flatten)]
    pub contact: Contact,
    pub school: School,
    pub packet: i32,
    #[serde(skip_serializing_if = "is_zero")]
    pub packet_fraction_1e4: i32,
    pub before_defense: i32,
    #[serde(skip_serializing_if = "is_zero")]
    pub before_defense_fraction_1e6: i32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub critical: bool,
    pub resistance: i32,
    pub reduction_pct: i32,
    pub penetration_pct: i32,
    pub effective_resistance: f64,
    pub durability_pct: i32,
    /// Fraction of one percentage point, attributed only to the missing-health ramp.
    #[serde(skip_serializing_if = "is_zero")]
    pub trait_bonus_fraction_1e4: i32,
    pub durability_sources: DurabilitySources,
    /// Hypothetical displayed damage if separate reductions multiply.
    pub alternative_damage: i32,
    pub alternative_delta: i32,
    pub flat_block: i32,
    pub after_defense: i32,
    #[serde(skip_serializing_if = "is_zero")]
    pub deferred: i32,
    #[serde(skip_serializing_if = "is_zero")]
    pub transferred: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redirected_from: Option<usize>,
}

impl DamageRecord {
    pub(super) fn direct(src: usize, dst: usize, t: i32, amount: i32) -> Self {
        let hit = Hit {
            school: School::True,
            ..Hit::new(src, dst, amount, false)
        };
        let contact = Contact {
            critical: false,
            launched: t,
            tick: t,
            source: src,
            target: dst,
            trigger: Trigger::Effect,
            displayed: amount,
            absorbed: 0,
            hp_lost: amount,
            overkill: 0,
        };
        Mitigation {
            raw: amount,
            damage: amount,
            displayed: amount,
            ..Default::default()
        }
        .record(hit, contact)
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Mitigation {
    pub raw: i32,
    remainder: i32,
    pub damage: i32,
    pub displayed: i32,
    resistance: i32,
    reduction: i32,
    penetration: i32,
    effective: i32,
    durability: i32,
    factors: DurabilitySources,
    flat: i32,
}
impl Mitigation {
    pub(super) fn record(self, h: Hit, contact: Contact) -> DamageRecord {
        let alternative =
            self.factors
                .multiplied(self.raw, self.remainder, self.effective, self.flat);
        DamageRecord {
            contact,
            durability_sources: self.factors,
            alternative_damage: alternative,
            alternative_delta: alternative - self.displayed,
            school: h.school,
            packet: h.raw,
            packet_fraction_1e4: h.remainder,
            critical: h.critical,
            before_defense: self.raw,
            before_defense_fraction_1e6: self.remainder,
            resistance: self.resistance,
            reduction_pct: self.reduction,
            penetration_pct: self.penetration,
            effective_resistance: f64::from(self.effective) / 10_000.,
            durability_pct: self.durability,
            trait_bonus_fraction_1e4: self.factors.trait_bonus_fraction_1e4,
            flat_block: self.flat,
            after_defense: self.damage,
            deferred: 0,
            transferred: 0,
            redirected_from: None,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Impact {
    pub model: Model,
    pub tick: i32,
    pub overtime: i32,
    pub aura: bool,
    pub concealed: bool,
    pub mist: bool,
    pub target: usize,
}

impl Impact {
    fn penetration(self, u: &Unit, h: Hit) -> i32 {
        if h.trigger != Trigger::Cast {
            return 0;
        }
        match (u.key, h.school) {
            (39, School::Magic) if self.model == Model::Calibrated => 40,
            (89, School::Physical) if self.model == Model::Calibrated => 35,
            (67, School::Physical | School::Magic) if u.selected() => 30,
            _ => 0,
        }
    }

    fn amplified(self, u: &Unit, v: &Unit, h: Hit) -> (i32, i32) {
        let mut amp = u.amp - 10 * i32::from(self.tick < u.weaken);
        if let Some(s) = &u.study {
            amp += if s.items.has(Gear::RadiantFlail) {
                10
            } else {
                5
            } * s.items.flail;
            if s.items.has(Gear::RadiantGiantSlayer) && v.stats().role == Role::Tank {
                amp += 30;
            }
            if s.items.has(Gear::GiantSlayer) && v.stats().role == Role::Tank {
                amp += 15;
            }
        }
        if u.wears(Gear::SlayerEmblem) {
            amp += crate::unit::mul_div(40, v.max - v.hp, v.max);
        }
        if u.study
            .as_ref()
            .is_some_and(|s| self.tick < s.traits.captivated)
        {
            amp = amp * 90 / 100;
        }
        let base = if u.key == 59 && self.model == Model::Calibrated {
            u.marked_damage(self.target, h.raw)
        } else {
            h.raw
        };
        // Amplification is part of the same packet as mitigation. A 120
        // spell with 4% amp into 35 MR displays 92, not floor(124/1.35).
        if self.model == Model::Calibrated {
            let mut scaled = (i64::from(base) * 10_000 + i64::from(h.remainder)) * i64::from(amp);
            if self.overtime != 0 {
                scaled = crate::study::compounded(scaled, self.overtime);
            }
            return ((scaled / 1_000_000) as i32, (scaled % 1_000_000) as i32);
        }
        (
            overtime(
                crate::unit::mul_div(base, amp, 100),
                self.overtime,
                self.model == Model::Cadence,
            ),
            0,
        )
    }

    fn durability(self, v: &Unit, h: Hit) -> DurabilitySources {
        let mut factors = DurabilitySources::default();
        let pct = v.reduction;
        if pct > 0 {
            (factors.trait_bonus, factors.trait_bonus_fraction_1e4) =
                if self.model == Model::Calibrated {
                    crate::study::calibrated::durability(pct, v.max - v.hp, v.max)
                } else {
                    (pct + 7 * (v.max - v.hp) / v.max, 0)
                };
        }
        if v.stats().role == Role::Assassin && v.target != Some(h.src) {
            factors.role = 15;
        }
        if let Some(s) = &v.study {
            factors.ensemble = s.traits.renegade
                + s.personal.durability
                + 6 * i32::from(s.traits.rnb && h.trigger == Trigger::Cast);
            factors.artifact = 10 * i32::from(s.items.has(Gear::VoidGauntlet));
            factors.heartsteel = s.reduction;
            factors.augment = s.benefits.reduction;
            factors.visage = s.items.visage;
            factors.steadfast = s.items.steadfast;
            if h.basic && s.items.has(Gear::RadiantBramble) {
                factors.bramble = 10;
            }
            if v.hp * 2 > v.max && s.items.has(Gear::RadiantSteadfast) {
                factors.steadfast += 20;
            }
            if h.basic && s.items.has(Gear::Bramble) {
                factors.bramble = 5;
            }
            if v.hp * 2 > v.max && s.items.has(Gear::Steadfast) {
                factors.steadfast += 10;
            }
            if self.tick < s.timers.guarded_until {
                factors.ability = s.timers.guard_pct;
            }
            if s.personal.fame == Some(175) {
                factors.ability += 15;
            }
        }
        if self.mist {
            factors.ensemble += 10;
        }
        if self.concealed {
            factors.ability = 50;
        }
        factors
    }

    pub(super) fn mitigate(self, u: &Unit, v: &mut Unit, h: Hit) -> Mitigation {
        if h.school == School::True {
            // Fixed true components bypass mitigation. They remain subject to
            // shield absorption and actual HP available at contact.
            return Mitigation {
                raw: h.raw,
                damage: h.raw.max(1),
                displayed: h.raw.max(1),
                ..Default::default()
            };
        }
        let calibrated = self.model == Model::Calibrated;
        // A 57.5 opening arrow into 50 armor displayed 38, then a 59
        // critical against the same target. Snapshot physical reduction
        // before the activating packet. Other contacts in this tick see it.
        // Keep the old magic-shred ordering pending a separate observation.
        let prior_sunder = v.sunder;
        if !calibrated || h.trigger != Trigger::Effect {
            if u.wears(Gear::RadiantLastWhisper) {
                v.sunder = super::LIMIT + 1;
            } else if u.wears(Gear::LastWhisper) {
                v.sunder = if calibrated {
                    v.sunder.max(self.tick + 12)
                } else {
                    self.tick + 12
                };
            }
            if u.wears(Gear::RadiantVoidStaff) {
                v.shred = super::LIMIT + 1;
            } else if u.wears(Gear::VoidStaff) {
                v.shred = if calibrated {
                    v.shred.max(self.tick + 20)
                } else {
                    self.tick + 20
                };
            }
        }
        if h.shred {
            v.shred = v.shred.max(self.tick + 16)
        }
        let (base, until) = match h.school {
            School::Physical => (v.armor, if calibrated { prior_sunder } else { v.sunder }),
            School::Magic => (v.resist, v.shred),
            School::True => unreachable!(),
        };
        let resistance = base + v.study.as_ref().map_or(0, |s| s.focus_armor);
        let reduction = if self.aura || self.tick < until {
            30
        } else {
            0
        };
        let penetration = self.penetration(u, h);
        let flat = match v.key {
            4 if v.hero => 0,
            // Separate basics still pay the flat cost. A concentrated
            // volley against 82 armor showed 58, then 71 rising to 89.
            // A second panel showed 74, then 90 rising to 113. Keep the
            // exception local to the observed fast projectile/channel sets.
            4 if calibrated
                && h.trigger == Trigger::Cast
                && matches!(u.key, 7 | 23 | 43)
                && !v
                    .study
                    .get_or_insert_with(Default::default)
                    .timers
                    .first_contact(h.src, h.launch, self.tick) =>
            {
                0
            }
            4 if calibrated => 7 + v.ranked([6, 9, 14, 17]) * v.power / 100,
            4 => [13, 16, 21][v.tier],
            _ => 0,
        };
        let (raw, remainder) = self.amplified(u, v, h);
        let factors = self.durability(v, h);
        let durability = factors.values().into_iter().sum::<i32>();
        // The review profile keeps the two percentages exact until damage
        // is quantized. The old replay format truncates resistance in stages.
        let (effective, scale) = if calibrated {
            (
                resistance.max(0) * (100 - reduction) * (100 - penetration),
                10_000,
            )
        } else {
            (
                resistance * (100 - reduction) / 100 * (100 - penetration) / 100,
                1,
            )
        };
        let denominator = 100 * scale + effective;
        // Splitting the product avoids widening the entire hot path. The
        // denominator is integral, so dropping a sub-unit remainder here
        // cannot change the final floor on a positive hit.
        let factor = i64::from(100 - durability) * i64::from(scale)
            - i64::from(factors.trait_bonus_fraction_1e4);
        let numerator = i64::from(raw) * factor + i64::from(remainder) * factor / 1_000_000
            - i64::from(flat) * i64::from(denominator);
        let displayed = (numerator / i64::from(denominator)).max(1) as i32;
        let damage = if self.model == Model::Cadence {
            v.study.as_mut().unwrap().points(numerator, denominator)
        } else {
            displayed
        };
        Mitigation {
            raw,
            remainder,
            damage,
            displayed,
            resistance,
            reduction,
            penetration,
            effective: if calibrated {
                effective
            } else {
                effective * 10_000
            },
            durability,
            factors,
            flat,
        }
    }
}
