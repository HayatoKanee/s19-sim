use crate::rules::{counts, Piece, Role::*, Stats, RECIPES, RULES};
use crate::study::{overtime, Deployment, Gear, Model, SideInputs, Study};
use serde::Serialize;

pub(crate) const BASE_CRIT: i32 = 25;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Frame(
    pub usize,
    pub i32,
    pub i32,
    pub i32,
    pub i32,
    pub i32,
    pub &'static str,
    pub i32,
    pub i32,
);

#[derive(Default, Clone)]
pub struct Unit {
    pub study: Option<Box<Study>>,
    pub key: usize,
    pub tier: usize,
    pub four_star: bool,
    pub hero: bool,
    pub overtime_immune: bool,
    pub cell: usize,
    pub hp: i32,
    pub max: i32,
    pub growth: i32,
    pub attack: i32,
    pub armor: i32,
    pub resist: i32,
    pub tempo: i32,
    pub charge: i32,
    pub mana: i32,
    pub cap: i32,
    pub frac: i32,
    pub overflow: i32,
    pub deferred: i32,
    pub regen: i32,
    pub power: i32,
    pub amp: i32,
    pub reduction: i32,
    pub bonus: i32,
    pub crit: usize,
    pub swift: i32,
    pub aura: i32,
    pub vamp: i32,
    pub missing: i32,
    pub encore: i32,
    pub target: Option<usize>,
    pub dealt: i32,
    pub absorbed: i32,
    pub action: &'static str,
    pub tie: u64,
    pub shield: i32,
    pub expires: i32,
    pub lock: i32,
    pub action_lock: i32,
    pub stun: i32,
    pub recovery: i32,
    pub fading: bool,
    pub sustain: i32,
    pub slow: i32,
    pub weaken: i32,
    pub shred: i32,
    pub sunder: i32,
    pub burn: i32,
    pub burn_src: Option<usize>,
    pub burn_next: i32,
    pub pulse: i32,
    pub orbs: i32,
    pub flurry: i32,
    pub boost_end: i32,
    pub heal_next: i32,
    pub casts: i32,
    pub attacks: i32,
    pub charges: i32,
    pub extra_speed: i32,
    pub mark: Option<usize>,
    pub support: i32,
    pub support_end: i32,
    pub rewind: Vec<(i32, i32)>,
    pub victims: u128,
}
// A high-tier split spell can exceed i32 during scaling, even when the
// final damage fits in a frame. Only truncate after the wide product.
pub(crate) fn mul_div(a: i32, b: i32, c: i32) -> i32 {
    (i64::from(a) * i64::from(b) / i64::from(c)) as i32
}
pub fn round(n: i32) -> i32 {
    (n as f64 / 100.).round_ties_even() as i32
}
impl Unit {
    pub fn stats(&self) -> &'static Stats {
        if self.hero {
            crate::study::heroes::sheet(self.key)
        } else if self.key < 94 {
            &RULES.units[self.key]
        } else {
            crate::combat::entities::stats(self.key)
        }
    }
    pub fn frame(&self) -> Frame {
        Frame(
            self.cell,
            self.hp,
            self.dealt,
            self.mana,
            self.shield,
            self.target.map_or(-1, |i| i as i32),
            self.action,
            self.absorbed,
            self.cap,
        )
    }
    pub fn gain(&mut self, n: i32, t: i32) {
        self.grant(n, t, false, false)
    }
    pub fn grant(&mut self, n: i32, t: i32, from_damage: bool, grouped: bool) {
        if self.cadence() && self.mana >= self.cap && !grouped {
            return;
        }
        if self.cap == 0 || t < self.lock || self.key == 1 || (t > 0 && matches!(self.key, 55 | 92))
        {
            return;
        }
        if self.flurry > 0 {
            self.deferred += n;
            return;
        }
        let extra = self.study.as_ref().map_or(0, |s| s.mana_percent);
        let v = self.frac + n * (100 + extra) / 100;
        self.frac = v % 100;
        let m = self.mana + v / 100;
        if from_damage && self.cadence() && m >= self.cap {
            self.frac = 0;
            self.mana = self.cap;
            return;
        }
        self.overflow = (self.overflow + (m - self.cap).max(0)).min(self.cap);
        self.mana = m.min(self.cap);
    }
    pub fn heal(&mut self, n: i32, t: i32) {
        if self.hp == 0 {
            return;
        }
        let mut n = self.received(n);
        if self.burn >= t && self.burn_src.is_some() {
            n = n * 67 / 100;
        }
        let extra = (n - (self.max - self.hp)).max(0);
        if extra > 0 {
            if let Some(s) = self
                .study
                .as_mut()
                .filter(|s| s.benefits.blessing > s.benefits.barrier)
            {
                let gain = extra.min(s.benefits.blessing - s.benefits.barrier);
                s.benefits.barrier += gain;
                self.shield += gain;
            }
        }
        let restored = n.min(self.max - self.hp).max(0);
        if let Some(counter) = self
            .study
            .as_mut()
            .and_then(|s| s.personal.tour_restored.as_mut())
        {
            *counter += restored;
        }
        self.count_sustain(restored);
        self.hp = (self.hp + n).min(self.max);
    }
    pub fn protect(&mut self, n: i32, t: i32) {
        self.protect_for(n, t, 16)
    }
    pub fn protect_for(&mut self, n: i32, t: i32, duration: i32) {
        let before = self.shield;
        self.shield = self.shield.max(
            self.shield_amount(n)
                + self.study.as_ref().map_or(0, |s| {
                    s.reserved
                        + s.benefits.barrier
                        + s.items.temporary
                        + s.items.decaying
                        + s.traits.song_shield
                }),
        );
        self.count_sustain(self.shield - before);
        self.expires = t + duration;
    }
    pub fn ready(&self, t: i32) -> bool {
        match self.key {
            55 | 1 => false,
            92 => t >= (self.casts + 1) * 16,
            _ => {
                self.flurry == 0
                    && self.charges == 0
                    && t >= self.lock
                    && self.cap > 0
                    && self.cap == self.mana
            }
        }
    }
    pub(crate) fn bonus_speed_pct(&self, t: i32) -> i32 {
        let base = self.stats().speed.max(1);
        let extra = (self.current_tempo(t) - base) * 1_000 + self.flurry_milli();
        (extra.max(0) + 5 * base) / (10 * base)
    }
    // A 0.75 attack rate with 50% bonus gains 112.5 charge per tick.
    // Rounding the bonus first would make the effective bonus 51%.
    fn flurry_milli(&self) -> i32 {
        if self.flurry > 0 && self.study.as_ref().is_some_and(|s| s.timers.flurry_bonus) {
            self.stats().speed * (300 + 2 * self.power)
        } else {
            0
        }
    }
    fn current_tempo(&self, t: i32) -> i32 {
        let mut speed = self.tempo + self.extra_speed;
        if self.swift != 0 {
            speed += round(self.stats().speed * self.swift * 5.min((t - 1) / 8));
        }
        if let Some(s) = &self.study {
            speed += self.extra_tempo(t);
            speed += s.timers.attack_speed;
            if s.stacks != 0 {
                speed += round(
                    s.stacks
                        * if s.items.has(Gear::RadiantRageblade) {
                            16
                        } else {
                            7
                        }
                        * ((t - 1) / 4),
                );
            }
            if t < s.timers.volley_until {
                speed += round(self.stats().speed * 75);
            }
        }
        if self.flurry > 0 && self.flurry_milli() == 0 {
            speed += self.stats().speed * self.power / 200;
        }
        speed
    }
    pub fn recharge(&mut self, t: i32, ot: i32, model: Model) {
        if self.regen != 0 && !(self.cadence() && self.stats().role == Caster) {
            self.gain(self.regen * 25, t)
        }
        if self.charge >= 400 {
            return;
        }
        let mut speed = if self.key == 55 && self.study.as_ref().is_some_and(|s| s.personal.violin)
        {
            self.stats().speed
        } else {
            self.current_tempo(t)
        };
        let flurry = self.flurry_milli();
        if flurry > 0 {
            let mut milli = speed * 1_000 + flurry;
            if self.slow > t {
                milli = milli * 80 / 100;
            }
            let carry = &mut self.study.as_mut().unwrap().timers.flurry_carry;
            milli += *carry;
            *carry = milli % 1_000;
            speed = milli / 1_000;
        } else if self.slow > t {
            speed = speed * 80 / 100
        }
        let adjusted = overtime(
            speed,
            ot,
            matches!(model, Model::Cadence | Model::Calibrated),
        );
        self.charge += if self.artifact().is_some() {
            self.relic_speed(adjusted)
        } else {
            adjusted
        };
    }
}

const BODYGUARD: usize = 8;

impl Unit {
    pub(crate) fn guards_side(&self, model: Model) -> bool {
        self.stats().has(BODYGUARD) || (model == Model::Calibrated && self.wears(Gear::Bodyguard))
    }
}

/// The team aura applies once to every member. The older replay profiles
/// included it only at the first member breakpoint.
fn bodyguard_aura(count: usize, member: bool, model: Model) -> i32 {
    const SHARED: i32 = 15;
    match (count, member) {
        (0..=1, _) => 0,
        (_, false) => SHARED,
        (2..=3, true) => SHARED + 22,
        (n, true) => {
            let personal = if n < 6 { 55 } else { 105 };
            personal + SHARED * i32::from(model == Model::Calibrated)
        }
    }
}

pub fn deploy(
    team: &[Piece],
    right: bool,
    stage: usize,
    scale: i32,
    perks: &[String],
    inputs: SideInputs<'_>,
) -> Vec<Unit> {
    let squad = inputs.choices.small_squad(team, &inputs);
    let SideInputs {
        model,
        choices,
        gear,
        augments,
        history,
        gambler_gold,
    } = inputs;
    let modifiers = crate::study::Bonuses::new(team, augments);
    let cadence = model == Model::Cadence;
    let heroes = crate::study::heroes::Heroes::new(team, gear, augments, model);
    let mut c = heroes.counts(team, gear, model);
    choices.feature.include(&mut c, team, gear, model);
    let lineup = crate::study::lineup::Lineup::from(team, gear, model, &c, choices);
    let mixer = crate::study::mix::Mix::from(model, c[18], history);
    let empty_history = crate::study::AugmentHistory::default();
    let effects = if model == Model::Calibrated {
        crate::study::benefits::Roster::new(
            team,
            gear,
            augments,
            history.unwrap_or(&empty_history),
            choices,
            heroes,
            c,
        )
    } else {
        None
    };
    let natural_heart = if choices.heart_guest()
        || c[6] > 0 && gear.iter().any(|g| g.contains(&Gear::Heartsteel))
    {
        counts(team)[6]
    } else {
        c[6]
    };
    let emblem = gear.iter().any(|g| g.contains(&Gear::Heartsteel));
    let has = |k| team.iter().any(|p| p.0 == k) as i32;
    let perk = |k: &str| perks.iter().any(|s| s == k) as i32;
    let kda = matches!(lineup.stars, 3 | 4) || (model == Model::Calibrated && lineup.stars >= 5);
    team.iter()
        .enumerate()
        .map(|(index, p)| {
            let items = gear.get(index).map_or(&[][..], |g| g.as_slice());
            let k = p.0;
            let hero = heroes.active(index);
            let s = if hero {
                crate::study::heroes::sheet(k)
            } else {
                &RULES.units[k]
            };
            let groups = heroes.groups(index, k, items, model) | choices.feature.bits(k);
            let member = |g: usize| groups & (1u32 << g) != 0;
            let tour = history
                .and_then(|s| s.tour)
                .filter(|_| model == Model::Calibrated);
            let raised = member(10) && tour.is_some_and(|t| t.girls) && model.fourth_sheet(k);
            let stars = if raised { 4 } else { p.1 };
            let tier = (stars - 1).min(2);
            let four_star = model == Model::Calibrated && stars == 4;
            let ad = if four_star && hero {
                crate::study::heroes::fourth(k)
            } else if four_star {
                crate::study::calibrated::FOUR_AD[k]
            } else if model == Model::Calibrated {
                crate::study::calibrated::attack(k, tier, s.ad[tier])
            } else {
                s.ad[tier]
            };
            let mut buff = [0; 4];
            for &id in &p.3 {
                let recipe = RECIPES[id];
                for &part in recipe {
                    buff[part] += if recipe.len() == 2 { 5 } else { 4 }
                }
            }
            let bonus = if member(2) {
                match c[2] {
                    7.. => 40,
                    5.. => 35,
                    3.. => 15,
                    _ => 0,
                }
            } else {
                0
            };
            let reduction = if member(14) {
                match c[14] {
                    6.. => 35,
                    4.. => 28,
                    2.. => 18,
                    _ => 0,
                }
            } else {
                0
            };
            let arcane = crate::study::lineup::arcanist_bonus(member(17), c[17]);
            let mut regen = if s.role == Caster { 2 } else { 0 };
            if c[12] >= 2 {
                regen += if member(12) {
                    c[12].min(6) as i32 + i32::from(matches!(c[12], 4 | 5))
                } else {
                    1
                }
            }
            if k == 81 {
                regen += [10, 10, 40][tier]
            }
            let mut tempo = s.speed + 5 * buff[3] + 10 * perk("haste");
            if c[16] >= 2 {
                tempo += round(s.speed * 10)
            }
            if s.role == Fighter {
                tempo += round(s.speed * [5, 10, 20, 30, 30][stage.clamp(2, 6) - 2])
            }
            let wearing = choices.is_emblem(k) && items.contains(&Gear::Heartsteel);
            let weight = choices.weight(k, natural_heart, wearing) + squad;
            // "Every" is tested as a separate grant of all seven natural
            // bonuses. This stacking order still needs an observed holder.
            let personal = 125 * i32::from(wearing && choices.selected(k));
            let heart = |key, amount| amount * (has(key) * weight + personal) / 100;
            let slayer = if member(5) { 3.min(c[5] / 2) } else { 0 };
            let hyper = if member(9) { 5.min(c[9]) } else { 0 };
            tempo += round(
                s.speed * (heart(73, 6) + [0, 20, 35, 55][slayer] + [0, 0, 10, 15, 20, 33][hyper]),
            );
            let guard_emblem = model == Model::Calibrated && items.contains(&Gear::Bodyguard);
            let aura = bodyguard_aura(c[BODYGUARD], member(BODYGUARD) || guard_emblem, model);
            let defense = 6 * buff[1] + 10 * perk("armor") + heart(41, 8) + aura;
            let grant = crate::study::benefits::Grants::for_unit(&effects, index, s, items);
            let base_health = if four_star && !hero {
                crate::study::calibrated::health(k, s.hp[3])
            } else {
                s.hp[stars - 1]
            };
            let flat = base_health * scale / 100
                + grant.flat
                + modifiers.as_ref().map_or(0, |m| m.flat)
                + items.iter().map(|g| g.health()).sum::<i32>()
                + 40 * buff[2]
                + 120 * perk("vigor")
                + heart(9, 75)
                + [0, 0, 100, 150, 200, 350][hyper]
                + 100 * i32::from(c[1] >= 2)
                + if model == Model::Calibrated && member(0) {
                    match c[0] {
                        7.. => 400,
                        5.. => 225,
                        3.. => 100,
                        _ => 0,
                    }
                } else {
                    0
                };
            let (before, after) = if member(1) || items.contains(&Gear::Frontman) {
                match c[1] {
                    6.. => (35, 60),
                    4.. => (22, 40),
                    2.. => (15, 25),
                    _ => (0, 0),
                }
            } else {
                (0, 0)
            };
            let [mix_hp, mix_ad, mix_ap, mix_gold] = mixer.portion(member(18));
            let mix = if model == Model::Calibrated {
                0
            } else {
                choices.health(k)
            } + grant.percent
                + items.iter().map(|g| g.health_pct()).sum::<i32>();
            let (before, after) = (before + mix, after + mix);
            let mut hp = flat + mul_div(flat, 100 * before + mix_hp, 10000);
            let mut growth = flat * (after - before) / 100;
            if k == 9 && !hero {
                hp += (hp - base_health).max(0) * 30 / 100;
                growth = growth * 130 / 100
            }
            let cap = if kda && member(10) {
                round(
                    s.cap
                        * if model == Model::Calibrated && lineup.stars >= 10 {
                            90
                        } else {
                            92
                        },
                )
            } else {
                s.cap
            };
            let mut u = Unit {
                key: k,
                hero,
                tier,
                four_star,
                cell: if right {
                    27 - p.2 as usize
                } else {
                    28 + p.2 as usize
                },
                hp,
                max: hp,
                growth,
                attack: (ad * scale / 100 + 6 * buff[0]) * (100 + bonus) / 100,
                armor: s.armor + defense,
                resist: s.resist + defense,
                tempo,
                charge: 200,
                cap,
                mana: if matches!(k, 1 | 55 | 92) {
                    0
                } else {
                    s.cap.min(s.start + 15 * perk("focus"))
                },
                power: (100 + bonus + arcane) * scale / 100 + heart(51, 7) + choices.power(k),
                amp: if c[4] >= 2 && member(4) {
                    if model == Model::Calibrated {
                        match c[4] {
                            6.. => 135,
                            4.. => 120,
                            _ => 108,
                        }
                    } else {
                        108
                    }
                } else {
                    100
                },
                regen,
                reduction,
                swift: if c[16] >= 2 && (member(16) || items.contains(&Gear::Swiftstriker)) {
                    [5, 8, 15, 22][c[16].min(5) - 2]
                } else {
                    0
                },
                encore: if member(11) {
                    [0, 25, 50][(c[11] / 2).min(2)]
                } else {
                    0
                },
                pulse: if hero {
                    0
                } else if k == 4 && four_star {
                    50
                } else if k == 4 {
                    [12, 18, 30][tier]
                } else {
                    0
                },
                aura,
                crit: (BASE_CRIT + heart(18, 10)) as usize,
                bonus: heart(3, 7),
                vamp: heart(67, 5) + if hero && k == 6 { 18 } else { 0 },
                missing: [0, 8, 10, 12][slayer],
                action: "idle",
                sustain: 100,
                ..Unit::default()
            };
            if let Some(m) = &modifiers {
                m.apply(&mut u, team, p.2);
            }
            u.equip_opening(
                items,
                Deployment {
                    cadence,
                    flat,
                    levels: (before, after),
                    base: base_health,
                    duo: c[12] == 2 && member(12),
                    legacy_aura: (model != Model::Calibrated).then_some(aura + heart(41, 8)),
                    gold: gambler_gold.get(index).copied().unwrap_or(0),
                },
            );
            if let Some(m) = &modifiers {
                m.install(&mut u, p.2);
            }
            if model == Model::Calibrated {
                let mut personal = lineup;
                if let Some(extra) = &effects {
                    grant.apply(&mut u);
                    personal = extra.lineup(lineup, p.2);
                    if extra.jazz && member(20) {
                        personal.jazz_health = personal.jazz_health * 5 / 2;
                        personal.jazz_amp = personal.jazz_amp * 5 / 2;
                    }
                }
                u.bonus += round(mix_ad);
                u.power += round(mix_ap);
                if mix_gold > 0 {
                    u.study
                        .get_or_insert_with(Default::default)
                        .personal
                        .mix_gold = mix_gold;
                }
                personal.deploy(&mut u, p.2, groups, &c);
                if member(7) && tour.is_some_and(|v| v.remix) {
                    u.study
                        .get_or_insert_with(Default::default)
                        .traits
                        .extra_true = 99;
                }
                if grant.state.amplified_staff && u.power >= 110 {
                    u.regen += 2;
                    u.study.as_mut().unwrap().benefits.amplified_staff = false;
                }
            }
            if emblem {
                // Emblem durability is an active team bonus, separate from
                // the wearer's explicitly selected ability.
                let durability = if model == Model::Calibrated {
                    3 * weight / 100
                } else {
                    3
                };
                u.study.get_or_insert_with(Default::default).reduction += durability;
            }
            if model == Model::Calibrated {
                // Frontliners can start attacking on the second tick if in
                // range. Ordinary recharge applies after the opening.
                u.charge = match s.role {
                    Tank | Fighter => (400 - 2 * u.tempo).max(0),
                    Assassin if k == 36 => (400 - 3 * u.tempo).max(0),
                    Marksman if k == 12 => (400 - u.tempo).max(0),
                    _ => u.opening_charge(),
                };
                if c[12] == 2 && member(12) {
                    u.study.get_or_insert_with(Default::default).duo = true;
                }
            }
            choices.apply(&mut u, weight);
            if u.hero && u.key == 4 {
                u.study.get_or_insert_with(Default::default).form.lightning =
                    2 * i32::from(history.and_then(|x| x.lightning_kills).unwrap_or_default());
            }
            if guard_emblem {
                // Sample total opening defenses after all items and selections.
                // In-combat re-sampling on transient effects remains unverified.
                u.convert_defenses(0);
            }
            u
        })
        .collect()
}
