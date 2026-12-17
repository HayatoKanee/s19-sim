use super::hits::Allocation;
use super::*;
use crate::study::calibrated::Amount;
use crate::{grid::center, study::calibrated, unit::mul_div};

fn replacement(key: usize) -> Option<(i32, i32, [i32; 3])> {
    Some(match key {
        36 => (3, 200, [80, 120, 190]),
        54 => (2, 125, [235, 350, 1800]),
        63 => (3, 0, [175, 265, 2400]),
        86 => (5, 100, [110, 165, 2000]),
        _ => return None,
    })
}
fn portion(total: i32, k: i32, n: i32) -> i32 {
    total * (k + 1) / n - total * k / n
}
fn ratio(u: &Unit) -> f64 {
    u.hp as f64 / u.max as f64
}

impl Fight {
    fn burst(&mut self, h: Hit, delay: i32, n: i32) {
        for k in 0..n {
            let raw = portion(h.raw, k, n);
            if raw > 0 {
                let gap = if self.model.timed_spells() && self.units[h.src].key == 9 && n == 2 {
                    2
                } else {
                    1
                };
                self.queue(Hit { raw, ..h }, delay + gap * k)
            }
        }
    }
    pub(super) fn basic(&mut self, i: usize, j: usize) {
        if i >= self.ordinary && self.units[i].key != 91 {
            return self.summoned_attack(i, j);
        }
        let t = self.now;
        // Calibrated attacks have a separate release step. Projectiles
        // retain their travel time after release.
        let delay = i32::from(self.model == Model::Calibrated)
            + if self.units[i].reach() > 1 {
                if self.model == Model::Cadence {
                    (self.dist(i, j) + 2) / 3
                } else {
                    (self.dist(i, j) + 4) / 5
                }
            } else {
                0
            };
        if self.model == Model::Calibrated && self.units[i].key != 93 && i < self.ordinary {
            let side = self.side(i);
            self.teams[side].counters.attacks += 1;
            self.teams[side].counters.swift +=
                i32::from(self.units[i].stats().has(16) || self.units[i].wears(Gear::Swiftstriker));
        }
        let u = &mut self.units[i];
        let (key, z, p) = (u.key, u.tier, u.power);
        let stats = u.stats();
        if key == 93 {
            return;
        }
        if let Some(log) = &mut self.ledger {
            log.attacks.push((t, i, j));
        }
        u.action = "attack";
        u.charge -= 400;
        let flurry = u.flurry > 0;
        let calibrated = self.model == Model::Calibrated;
        let ad_x2 = if calibrated {
            u.ad_x2()
        } else {
            2 * u.legacy_attack_pct()
        };
        let attack_product = i64::from(u.attack) * i64::from(ad_x2);
        let mut raw = (attack_product / 200) as i32;
        let pending = self.model == Model::Cadence && stats.role == Role::Tank;
        let mana = u.on_hit_mana() * 100;
        if calibrated && key == 36 && u.casts > 0 && u.charges == 0 {
            // A normal swing following the slashes has a recovery step.
            u.action_lock = t + 2;
        }
        if key == 1 {
            u.mana = (u.mana + 1) % u.cap;
            if u.mana == 0 {
                u.action = "empowered";
                raw = if u.four_star {
                    460 * ad_x2 / 200
                } else {
                    raw * 3
                };
                u.tempo += ((stats.speed * 9 * p) as f64 / 10000.).round_ties_even() as i32
            }
        } else if !flurry && pending {
            u.study.as_mut().unwrap().attack_pending[0] = 500 + mana;
        } else if !flurry {
            u.gain(
                mana + match stats.role {
                    Role::Tank => 500,
                    Role::Caster => 700,
                    _ => 1000,
                },
                t,
            )
        }
        if key == 8 && u.hero && u.study.as_ref().is_some_and(|s| s.form.axes > 0) {
            u.study.as_mut().unwrap().form.axes -= 1;
            u.action = "empowered";
        }
        if !calibrated && key == 8 && !u.hero && !u.fading {
            u.heal(u.ranked([12, 16, 25, 34]) * p / 100 + u.max / 100, t)
        }
        if flurry {
            raw = 3 * u.ranked([35, 53, 80, 135]) * ad_x2 / 200;
            u.flurry -= 1
        }
        u.attacks += 1;
        let mut voices = 0;
        let mut violin_damage = 0;
        let mut extras = Vec::new();
        let mut add = |amount, magic, dt| extras.push((Hit::new(i, j, amount, magic), delay + dt));
        match key {
            55 if calibrated => {
                let count = (u.attacks - 1) % 4 + 1;
                let ad = ad_x2 + 2 * (u.bonus_speed_pct(t) * 4 / 5);
                u.mana = 4 - count;
                raw = u.attack * ad / 200;
                violin_damage = [25, 38, 124][z] * ad / 200;
                voices = if u.attacks >= 13 {
                    ((u.attacks - 13) / 4) * 3 + count.min(3)
                } else {
                    count.min(3)
                };
                if count == 4 {
                    u.action = "empowered";
                    raw += ([80, 120, 744][z] * ad + 2 * [14, 21, 104][z] * p) / 200;
                }
            }
            55 => {
                let count = (u.attacks - 1) % 4 + 1;
                u.mana = 4 - count;
                raw += [25, 38, 124][z] * count.min(3);
                if count == 4 {
                    u.action = "empowered";
                    raw += [94, 141, 848][z]
                }
            }
            92 => {
                let r = self.counter[i]
                    .get_or_insert_with(|| Box::new(stream(self.key, 1, self.slot[i])));
                let (start, range) = if calibrated && z == 2 { (4, 7) } else { (1, 4) };
                let earned = start + r.below(range) as i32;
                if calibrated {
                    u.mana += earned;
                    u.cap = u.cap.max(u.mana);
                } else {
                    u.mana = u.cap.min(u.mana + earned);
                }
            }
            42 if calibrated && u.attacks % 3 == 0 => {
                let v = u.mixed([35, 53, 85, 0], [6, 9, 15, 0]);
                for n in 0..3 {
                    add(v, false, n);
                }
            }
            42 if u.attacks % 3 == 0 => add([123, 186, 300][z] * p / 100, false, 0),
            41 if u.selected() => {
                let focus = u.study.as_ref().map_or(0, |s| s.focus_armor);
                add(
                    (u.armor + u.resist + 2 * focus) * [50, 75, 120][z] / 100,
                    false,
                    0,
                );
            }
            73 => {
                let blades = (u.attacks / 4 + 5 * i32::from(u.selected())).min(15);
                raw += blades * [9, 14, 200][z];
                if calibrated && blades == 15 {
                    u.finish_blades();
                }
            }
            57 => {
                if calibrated {
                    if let Some(s) = u.study.as_mut().filter(|s| s.personal.rain_end > t) {
                        s.personal.swords += 1;
                    }
                }
                add([45, 67, 500][z] * p / 100, true, 0);
            }
            59 => add([50, 75, 500][z] * p / 100, true, 0),
            74 if calibrated && u.study.as_ref().is_some_and(|s| s.timers.boosted) => {
                add(
                    u.max * [3, 3, 100][z] / 100 + [50, 75, 1000][z] * p / 100,
                    true,
                    0,
                );
            }
            75 => add([60, 90, 1000][z] * p / 100, true, 0),
            85 if !calibrated => {
                let total = [85, 130, 1337][z] * p / 100;
                for k in 0..15 {
                    add(portion(total, k, 15), true, 4 * (k + 1))
                }
            }
            _ => (),
        }
        if u.support > 0 {
            add(u.support, true, 0)
        }
        let silver = calibrated && key == 63 && u.charges > 0;
        let shotgun = calibrated && key == 54 && u.charges > 0;
        if u.charges > 0 {
            u.action = "empowered";
            raw =
                replacement(key).unwrap().2[z] * (if key == 86 { 2 * p } else { u.ad_x2() }) / 200;
            if shotgun {
                raw = u.mixed([42, 63, 325, 0], [5, 7, 35, 0]);
            }
            u.charges -= 1;
            if u.charges == 0 {
                u.extra_speed = 0
            }
        }
        let r = self.crit[i].get_or_insert_with(|| Box::new(stream(self.key, 5, self.slot[i])));
        let critical = r.below(100) < u.crit;
        let extra_crit =
            40 * i32::from(critical && u.wears(Gear::RenegadeEmblem) && r.below(2) == 0);
        if !flurry && key != 1 && (u.wears(Gear::Nashor) || u.wears(Gear::RadiantNashor)) {
            let gain =
                if critical { 400 } else { 200 } + 200 * i32::from(u.wears(Gear::RadiantNashor));
            if pending {
                u.study.as_mut().unwrap().attack_pending[1] = gain;
            } else {
                u.gain(gain, t);
            }
        }
        let mut remainder = 0;
        let mut magic_combo = false;
        if calibrated && (key == 67 || (key == 8 && u.hero && u.action == "empowered")) {
            let (base, magic) = if key == 67 {
                u.combo_packet(Amount::points([116, 174, 261][z]).ratio(1, 2))
            } else {
                (
                    u.mixed_amount([155, 235, 375, 640], [15, 20, 30, 50]),
                    false,
                )
            };
            let hit = if critical {
                base.ratio(u.crit_percent() + extra_crit, 100)
            } else {
                base
            };
            magic_combo = magic;
            raw = hit.whole();
            remainder = hit.fraction();
        } else if calibrated && u.action == "attack" && !flurry && key != 55 {
            // Carry ordinary AD scaling through the crit roll, then through
            // amplifier and resistance. A replacement has its own packet.
            let scaled = (i64::from(raw) * 200 + attack_product % 200)
                * i64::from(if critical {
                    u.crit_percent() + extra_crit
                } else {
                    100
                })
                / 2;
            raw = (scaled / 10_000) as i32;
            remainder = (scaled % 10_000) as i32;
        } else if critical {
            raw = mul_div(raw, u.crit_percent() + extra_crit, 100)
        }
        let mut main = Hit::new(
            i,
            j,
            raw,
            magic_combo || (key == 86 && u.action == "empowered"),
        );
        main.basic = true;
        main.remainder = remainder;
        main.critical = critical;
        if u.wears(Gear::SilvermereDawn) {
            main.stun = 3;
        }
        if flurry && u.flurry == 0 {
            let deferred = std::mem::take(&mut u.deferred);
            u.gain(deferred, t)
        }
        let orb = if calibrated && u.orbs > 0 {
            u.mixed([14, 21, 33, 56], [3, 5, 7, 12])
        } else {
            [17, 26, 40][z]
        };
        let bonus_bomb = u.ranked([37, 56, 84, 143]);
        let (orbs, max) = (u.orbs, u.max);
        // Snapshot the whole empowered swing before Flickerblades or Titan
        // grants its next stack. Queue the spell packet in the same order.
        let brew = (key == 19 && u.boost_end >= t).then(|| u.brew(false));
        let frontman = u.study.is_some() && u.attack_effects(t, critical);
        if calibrated && u.wears(Gear::Swiftstriker) {
            let extra = 12 + 38 * (self.stage.clamp(2, 7) as i32 - 2) / 5;
            extras.push((
                Hit {
                    school: School::True,
                    ..Hit::new(i, j, extra, false)
                },
                delay,
            ));
        }
        let cards = calibrated && key == 86 && u.action == "empowered";
        if u.dragon_splash() {
            let amount = [100, 150, 3000][z] * p / 100;
            for k in self.available(1 - self.side(i)) {
                if self.dist(j, k) <= 1 {
                    extras.push((Hit::new(i, k, amount, true), delay));
                }
            }
        }
        if cards {
            let raw = mul_div([30, 45, 1000][z], p, 100);
            for k in self
                .nearest(j, &self.available(1 - self.side(i)))
                .into_iter()
                .filter(|&k| k != j)
                .take(2)
            {
                extras.push((Hit::new(i, k, raw, true), delay))
            }
        }
        if self.has_artifacts {
            self.artifact_attack(i, j, delay);
        }
        // Snapshot this launch before granting the stack for later actions.
        self.units[i].stack_kraken(calibrated);
        for (h, d) in extras {
            self.queue(h, d)
        }
        if calibrated && matches!(key, 75 | 79 | 83) {
            main = self.legendary_attacks(main, delay);
        }
        if shotgun {
            self.shotgun(main, delay)
        } else if voices > 0 {
            self.violin(main, delay, voices, violin_damage)
        } else if flurry {
            self.burst(main, delay, 3)
        } else {
            self.queue(main, delay)
        }
        if silver {
            // The physical shot and the max-HP rider have independent mitigation.
            // Do not crit, drain armor or trigger on-hit item effects twice.
            let raw = mul_div(self.units[j].max, [15, 25, 200][z], 1000);
            self.queue(
                Hit {
                    school: School::True,
                    ..Hit::new(i, j, raw, false)
                },
                delay,
            );
        }
        if let Some(damage) = brew {
            self.queue(Hit::new(i, j, damage, true), delay)
        }
        if calibrated && orbs > 0 {
            for _ in 0..orbs {
                self.queue(Hit::new(i, j, orb, false), delay);
            }
        } else if orbs > 0 {
            self.queue(Hit::new(i, j, orbs * orb, false), delay)
        }
        if frontman {
            self.queue(Hit::new(i, j, max * 12 / 100, true), delay);
        }
        if key == 13 {
            self.queue(Hit::new(i, j, bonus_bomb * p / 100, true), delay)
        }
    }
    fn primary(&self, i: usize, j: usize, foes: &[usize]) -> usize {
        let u = &self.units[i];
        if u.hero {
            return self.hero_target(i, j, foes);
        }
        if self.model == Model::Calibrated && (u.mounted() || u.key == 91) {
            return self.best_cluster(i, foes).unwrap_or(j);
        }
        if self.model == Model::Calibrated && u.key == 71 {
            return self.paint_lane(i, foes).1;
        }
        if self.model == Model::Calibrated && u.key == 52 {
            return self.shockwave_axis(i, foes).unwrap_or(j);
        }
        if self.model == Model::Calibrated && u.key == 36 {
            return foes
                .iter()
                .copied()
                .filter(|&k| self.dist(i, k) <= 3)
                .max_by_key(|&k| (radius(u.cell, self.units[k].cell), self.units[k].tie))
                .unwrap_or(j);
        }
        if !matches!(u.key, 0 | 14 | 40 | 59) {
            return j;
        }
        if u.key == 14 && self.model == Model::Calibrated {
            return foes
                .iter()
                .copied()
                .max_by_key(|&k| {
                    let v = &self.units[k];
                    (radius(u.cell, v.cell), v.tie)
                })
                .unwrap_or(j);
        }
        if u.key == 59 && self.model == Model::Calibrated {
            return foes
                .iter()
                .copied()
                .filter(|&k| self.dist(i, k) <= 4)
                .max_by_key(|&k| (self.dist(i, k), self.units[k].tie))
                .unwrap_or(j);
        }
        let goal = *foes
            .iter()
            .max_by_key(|&&k| {
                let v = &self.units[k];
                (
                    if matches!(u.key, 0 | 40) {
                        v.dealt
                    } else {
                        self.dist(i, k)
                    },
                    v.tie,
                )
            })
            .unwrap();
        if matches!(u.key, 40 | 59) || (u.key == 0 && self.model == Model::Calibrated) {
            return goal;
        }
        foes.iter()
            .filter_map(|&k| {
                ray(u.cell, self.units[goal].cell, self.units[k].cell)
                    .map(|d| (d, self.units[k].tie, k))
            })
            .min()
            .unwrap()
            .2
    }
    fn targets(&self, i: usize, j: usize, foes: &[usize]) -> Vec<usize> {
        let actor = &self.units[i];
        let s = actor.stats();
        let radius = if self.model == Model::Calibrated && actor.key == 50 {
            3
        } else if self.model == Model::Calibrated
            && (matches!(actor.key, 87 | 92)
                || (actor.key == 18 && actor.selected() && actor.casts % 3 == 0))
        {
            2
        } else {
            1
        };
        if s.nearest > 0 && !(self.model == Model::Calibrated && actor.key == 50) {
            let mut out = self.nearest(i, foes);
            out.truncate(s.nearest);
            return out;
        }
        if s.area == 0 {
            return vec![j];
        }
        let center = if s.self_centered { i } else { j };
        let mut out: Vec<_> = foes
            .iter()
            .copied()
            .filter(|&k| k != j && (s.duration > 5 || self.dist(center, k) <= radius))
            .collect();
        out.sort_by_key(|&k| (self.dist(center, k), self.units[k].tie));
        if s.duration > 5 {
            out.truncate(2)
        }
        out.insert(0, j);
        out
    }
    pub(super) fn cast(&mut self, i: usize, target: usize, foes: &[usize]) {
        if i >= self.ordinary && self.units[i].key != 91 {
            return self.idol_cast(i, target, foes);
        }
        if self.has_equipment_auras {
            self.spark(i);
        }
        if self.model == Model::Calibrated {
            self.team_cast(i, foes);
        }
        if self.has_artifacts {
            self.ally_cast(i);
        }
        let utility = self.units[i].wears(Gear::Horn);
        let j = self.primary(i, target, foes);
        if let Some(log) = &mut self.ledger {
            log.casts
                .push((self.now, i, if utility { -1 } else { j as i32 }));
        }
        let t = self.now;
        let u = &mut self.units[i];
        let (key, z, p) = (u.key, u.tier, u.power);
        let s = u.stats();
        u.casts += 1;
        if self.model == Model::Calibrated && key == 92 {
            u.study
                .get_or_insert_with(Default::default)
                .spend_beats(u.mana);
        }
        u.mana = std::mem::take(&mut u.overflow);
        if self.has_artifacts && u.artifact().is_some() {
            u.artifact_cast(t);
        }
        u.lock = t + s.mana_lock;
        u.action_lock = t + s.action_lock;
        if self.model == Model::Calibrated && key == 36 {
            // Estimated from the gap between the dive and the first visible
            // mana gain. Action lock is shorter than mana lock.
            u.lock = t + 9;
        }
        if self.model == Model::Calibrated && key == 70 && z == 2 {
            u.lock = t + 4;
            u.action_lock = t + 4;
        }
        if key == 2 {
            // The first half of the spin occupies the next two attack
            // increments. Do not discard regeneration during this interval.
            u.charge = if self.model == Model::Calibrated {
                -2 * u.tempo
            } else {
                0
            };
            u.lock = t + 4;
            u.action_lock = t + 4
        }
        if self.model == Model::Calibrated {
            u.progress_cast(t);
            u.cast_guard(t);
        }
        if self.model == Model::Cadence {
            u.cadence_cast(t);
        }
        u.max += u.growth;
        u.hp += std::mem::take(&mut u.growth);
        if self.model == Model::Calibrated && key == 74 {
            u.boost_mundo();
            u.recover_mundo(t);
            u.action = "pulse";
            return;
        }
        if utility {
            if self.model == Model::Calibrated {
                let side = usize::from(i >= self.split);
                self.teams[side].counters.meeps += 1;
            }
            u.action = "utility";
            if t > 120 {
                let effects = &mut u.study.as_mut().unwrap().items;
                effects.remove(Gear::Horn);
                effects.mana_on_hit -= 2;
                u.cap -= 130;
                u.mana = u.mana.min(u.cap);
            }
            return;
        }
        if u.hero {
            u.action = "cast";
            return self.hero_cast(i, j, foes);
        }
        if matches!(key, 5 | 24 | 42 | 54 | 55 | 63 | 81 | 86) {
            u.action = "pulse"
        } else {
            u.action = if s.shield[z] > 0 {
                "ward"
            } else if s.area > 0 {
                "pulse"
            } else {
                "bolt"
            };
            match key {
                12 => {
                    // One attack-speed increment pays for the orb upgrade.
                    // Subsequent attacks keep the current swing progress.
                    if self.model == Model::Calibrated {
                        u.lock = t + 1;
                        u.action_lock = t + 1;
                        u.charge -= u.tempo;
                    }
                    u.orbs += 1;
                    return;
                }
                16 => {
                    u.flurry = 6;
                    if self.model == Model::Calibrated {
                        u.study
                            .get_or_insert_with(Default::default)
                            .timers
                            .flurry_bonus = true;
                    }
                    return;
                }
                19 => {
                    u.boost_end = t + 20;
                    u.heal_next = t + 4;
                    return;
                }
                21 => u.tempo += round(s.speed * 15),
                57 if self.model == Model::Calibrated => {
                    let state = &mut u.study.get_or_insert_with(Default::default).personal;
                    state.rain_end = t + 16;
                    state.swords = 0;
                    u.extra_speed = round(s.speed * 80);
                    return;
                }
                45 if u.pulse == 0 => {
                    let extra = [220, 275, 400][z] * p / 100;
                    u.hp += extra;
                    u.max += extra;
                    u.pulse = [20, 30, 48][z];
                    if self.model == Model::Calibrated {
                        u.study
                            .get_or_insert_with(Default::default)
                            .timers
                            .demon_start = t;
                    }
                    return;
                }
                45 => u.pulse += [5, 8, 12][z],
                _ => (),
            }
            let healing = match (key, u.four_star) {
                (0, true) => 400,
                (6, true) => 775,
                (9, true) => 230,
                (20, true) => 900,
                _ => s.heal[z],
            };
            let mut heal = healing * p / 100 + u.max * s.heal_pct / 100;
            if self.model == Model::Calibrated && key == 50 {
                heal += mul_div(heal, (u.max - u.hp).max(0), u.max.max(1));
            }
            if s.gain_health[z] > 0 && (u.casts == 1 || key == 29) {
                let extra = (if u.four_star && key == 29 {
                    475
                } else if u.four_star && key == 0 {
                    470
                } else {
                    s.gain_health[z]
                }) * p
                    / 100;
                u.max += extra;
                u.hp += extra;
                heal = 0
            }
            heal += u.rewind.drain(..).map(|(_, n)| n).sum::<i32>();
            u.heal(heal, t);
            let shield = (if u.four_star && key == 15 {
                700
            } else if u.four_star && key == 10 {
                650
            } else {
                s.shield[z]
            }) * p
                / 100
                + u.max * s.shield_pct / 100;
            let shield = if u.mounted() { 0 } else { shield };
            if shield > 0 {
                let life = if self.model == Model::Calibrated {
                    calibrated::shield_ticks(key, z, false)
                } else {
                    16
                };
                u.protect_for(shield, t, life)
            }
            if shield > 0 && s.share {
                let ally = self.sides[self.side(i)]
                    .iter()
                    .copied()
                    .filter(|&k| {
                        let a = &self.units[k];
                        k != i && a.hp > 0 && a.hp < a.max
                    })
                    .min_by_key(|&k| {
                        (
                            self.dist(i, k),
                            ratio(&self.units[k]).to_bits(),
                            self.units[k].tie,
                        )
                    });
                if let Some(k) = ally {
                    self.units[k].protect(shield, t)
                }
            }
            self.emit(i, j, foes);
        }
        let u = &mut self.units[i];
        if let Some((count, percent, _)) = replacement(key) {
            u.charges = count;
            u.extra_speed = round(s.speed * percent);
            return;
        }
        match key {
            26 if self.model == Model::Calibrated => {
                // Observed half-second pulses, no mana during the field.
                // Preserve the independent animation lock for basic attacks.
                u.heal_next = t + 2;
                u.boost_end = t + 20;
                u.lock = t + 21;
            }
            5 | 26 => {
                u.heal_next = t + 4;
                u.boost_end = t + if key == 5 { 32 } else { 20 }
            }
            24 => {
                let odd = u.casts % 2 == 1;
                let speed = u.ranked([45, 55, 65, 85]) * p / 100;
                let extra = u.ranked([20, 30, 45, 75]) * p / 100;
                let health = u.ranked([175, 260, 395, 670]) * p / 100;
                let k = self
                    .available(self.side(i))
                    .into_iter()
                    .min_by_key(|&k| (ratio(&self.units[k]).to_bits(), self.units[k].tie))
                    .unwrap();
                let ally = &mut self.units[k];
                if odd {
                    ally.support_end = t + 20;
                    ally.support = extra;
                    if self.model == Model::Calibrated {
                        ally.whimsy(t, speed);
                    }
                } else if self.model == Model::Calibrated {
                    ally.grow(i, health, extra, t);
                } else {
                    ally.protect([175, 260, 395][z] * p / 100, t)
                }
            }
            42 => u.tempo += round(s.speed * 15),
            81 if self.model == Model::Calibrated => (),
            81 => u.tempo += round(s.speed * 30),
            73 if self.model == Model::Calibrated => {
                u.study
                    .get_or_insert_with(Default::default)
                    .timers
                    .volley_until = t + 16;
            }
            51 if self.model == Model::Calibrated => {
                self.spotlight(i, j);
            }
            90 if self.model == Model::Calibrated => (),
            51 | 90 => {
                let waves = key == 51 && u.selected();
                if waves {
                    for _ in 0..5 {
                        self.queue(Hit::new(i, j, [35, 52, 72][z] * p / 100, true), s.delay)
                    }
                }
                let amount = if key == 51 {
                    [340, 510, 2750]
                } else {
                    [650, 1000, 3000]
                }[z] * p
                    / (100 * foes.len() as i32);
                for &k in foes {
                    self.queue(Hit::new(i, k, amount, true), 2)
                }
            }
            93 => {
                let friends = self.available(self.side(i));
                let amount = [300, 650, 99999][z] * p / (100 * friends.len() as i32);
                for k in friends {
                    let duration = if self.model == Model::Calibrated {
                        calibrated::shield_ticks(key, z, false)
                    } else {
                        16
                    };
                    self.units[k].protect_for(amount, t, duration)
                }
            }
            _ => (),
        }
    }
    pub(super) fn spell_roll(&mut self, i: usize) -> bool {
        let u = &self.units[i];
        if !u.study.as_ref().is_some_and(|s| s.spell_crit) {
            return false;
        }
        if self.spell_crit.is_empty() {
            self.spell_crit.resize_with(self.units.len(), || None);
        }
        let r =
            self.spell_crit[i].get_or_insert_with(|| Box::new(stream(self.key, 6, self.slot[i])));
        r.below(100) < u.crit
    }
    fn emit(&mut self, i: usize, j: usize, foes: &[usize]) {
        let u = &self.units[i];
        let fourth = u.four_star;
        let (key, z, p) = (u.key, u.tier, u.power);
        let s = u.stats();
        let scale = if !s.physical {
            p
        } else if matches!(key, 29 | 36 | 41 | 53 | 66 | 67 | 82 | 87 | 90 | 92) {
            u.attack * u.ad_x2() / (2 * s.ad[z].max(1))
        } else {
            p + u.bonus
        };
        let calibrated = self.model == Model::Calibrated;
        let health_component = u.max * s.health_power / 100;
        let base = |v| mul_div(v, scale, 100) + health_component;
        let mut power = base(if calibrated && key == 92 && z == 2 {
            6600
        } else {
            s.power[z]
        });
        let mut budget = if calibrated {
            u.reviewed_spell(power)
        } else {
            Amount::points(power)
        };
        if key == 18 && u.selected() {
            budget = budget.ratio(125, 100);
        }
        power = budget.whole();
        if !calibrated {
            power += power * u.encore / if key == 7 { 300 } else { 100 };
        }
        if power == 0 {
            return;
        }
        let critical = self.spell_roll(i);
        let u = &self.units[i];
        if critical {
            if calibrated {
                budget = budget.ratio(u.crit_percent(), 100);
                power = budget.whole();
            } else {
                power = mul_div(power, u.crit_percent(), 100);
            }
        }
        if calibrated {
            match key {
                84 if z == 2 || u.casts % 3 == 0 => return self.surf(i, j, foes, critical),
                7 | 23 | 84 => return self.volley(i, j, power, critical),
                36 => return self.dive(i, j, power, critical),
                0 | 14 => return self.launch_projectile(i, j, power, critical),
                26 => return self.sand_field(i, j, power, critical),
                28 => return self.poison_notes(i, j, foes, power, critical),
                32 => return self.bombs(i, j, foes, power, critical),
                30 | 31 => return self.channels(i, j, foes, budget, critical),
                27 => return self.ring(i, j, foes, budget, critical),
                34 | 52 | 53 => return self.line_spell(i, j, foes, power, critical),
                37 => return self.record(i, j, critical),
                43 => return self.split_beam(i, j, critical),
                49 => return self.foxfire(i, j, foes, critical),
                56 | 58 | 60 => return self.rapid_packets(i, foes, critical),
                48 => {
                    let count = 10
                        + u.study
                            .as_ref()
                            .map_or(0, |s| s.personal.sword_takedowns / 8);
                    let delay = s.delay;
                    for _ in 0..count {
                        self.queue(
                            Hit {
                                critical,
                                remainder: budget.fraction(),
                                ..Hit::new(i, j, power, false)
                            },
                            delay,
                        );
                    }
                    return;
                }
                75..=79 | 82 | 83 => return self.legends(i, j, foes, critical),
                71 => return self.skate(i, foes, critical),
                62 | 64 | 65 | 66 | 68 | 72 => return self.exchange(i, j, foes, critical),
                59 => return self.nails(i, j, foes, critical),
                67 => return self.combo(i, j, foes, critical),
                80 => return self.dance(i, j, foes, critical),
                87 => return self.fists(i, j, foes, power),
                85 | 88 | 90 | 93 => return self.finale(i, j, foes, power, critical),
                89 => return self.lasers(i, j, power, critical),
                91 => {
                    let n = [8, 8, 32][z];
                    let hit = Hit {
                        critical,
                        allocate: Allocation::Feathers(n),
                        ..Hit::new(i, j, power, true)
                    };
                    return self.queue(hit, s.delay);
                }
                92 => return self.beats(i, j, foes, power),
                _ => (),
            }
        }
        let timed = self.model.timed_spells();
        let line = timed && matches!(key, 3 | 20) && self.dist(i, j) == 1;
        let targets = if calibrated && matches!(key, 15 | 17 | 39) {
            self.cone(i, j, foes, if key == 17 { 1 } else { 2 })
        } else if line {
            let (x, y) = center(u.cell);
            let (a, b) = center(self.units[j].cell);
            std::iter::once(j)
                .chain(
                    foes.iter()
                        .copied()
                        .filter(|&k| center(self.units[k].cell) == (2 * a - x, 2 * b - y)),
                )
                .collect()
        } else {
            self.targets(i, j, foes)
        };
        if calibrated && key == 3 && line {
            self.queue(
                Hit {
                    motion: super::hits::Motion::Sweep,
                    ..Hit::new(i, j, 0, false)
                },
                0,
            );
        }
        let u = &self.units[i];
        if timed && key == 25 {
            self.queue(
                Hit {
                    allocate: Allocation::Beam,
                    ..Hit::new(i, j, power, true)
                },
                3,
            );
            return;
        }
        if timed && key == 37 {
            let direct = power * [155, 235, 370][z] / s.power[z];
            self.queue(
                Hit {
                    tracking: true,
                    ..Hit::new(i, j, direct, false)
                },
                4,
            );
            for n in 0..6 {
                let raw = portion(power - direct, n, 6);
                if raw > 0 {
                    self.queue(
                        Hit {
                            allocate: Allocation::Field,
                            ..Hit::new(i, j, raw, false)
                        },
                        4 + 2 * n,
                    );
                }
            }
            return;
        }
        if key == 2 {
            let splash = if u.four_star {
                mul_div(power, 485, 1525)
            } else {
                power * [120, 180, 285][z] / s.power[z]
            };
            if splash > 0 {
                for k in targets {
                    self.queue(Hit::new(i, k, splash, true), 0)
                }
            }
            if power > splash {
                self.queue(Hit::new(i, j, power - splash, true), 3)
            }
            return;
        }
        match key {
            44 if calibrated => {
                if u.study
                    .as_ref()
                    .is_some_and(|s| s.personal.marks & (1 << j) != 0)
                {
                    budget = budget.ratio(3, 2);
                    power = budget.whole();
                }
            }
            44 => {
                self.units[i].mark = if u.mark == Some(j) {
                    power = power * 3 / 2;
                    None
                } else {
                    Some(j)
                }
            }
            49 => power = power * (6 + (u.casts - 1) * if z == 2 { 4 } else { 2 }).min(14) / 6,
            66 if u.casts % 3 == 0 => power = base([610, 915, 4700][z]),
            72 if self.units[j].stats().role == Role::Tank => power = power * 3 / 2,
            88 if z == 2 || u.casts % 5 == 0 => power = [400, 640, 9999][z] * p / 100,
            _ => (),
        }
        let encore = if calibrated { self.units[i].encore } else { 0 };
        let n = if key == 43 { 4 } else { s.duration.max(1) };
        let count = targets.len() as i32;
        // Multi-tick allocations still split the integer budget exactly.
        if !calibrated || budget.whole() != power {
            budget = Amount::points(power);
        }
        for (idx, k) in targets.into_iter().enumerate() {
            let total = if matches!(key, 56 | 58 | 60 | 67 | 80 | 91 | 93) {
                Amount::points(power / count + i32::from((idx as i32) < power % count))
            } else if k == j || line || (calibrated && key == 17) {
                budget
            } else {
                let fallback = || budget.ratio(s.area, 100);
                if key == 13 && fourth {
                    budget.ratio(275, 600)
                } else if calibrated {
                    calibrated::secondary(key, z, budget, s.power[z]).unwrap_or_else(fallback)
                } else {
                    fallback()
                }
            };
            for step in 0..n {
                let raw = portion(total.whole(), step, n);
                if raw == 0 {
                    continue;
                }
                let h = Hit {
                    remainder: if calibrated {
                        total.periodic(step, n).fraction()
                    } else {
                        0
                    },
                    motion: if calibrated && key == 73 {
                        super::hits::Motion::Fragment
                    } else {
                        super::hits::Motion::None
                    },
                    stun: if calibrated {
                        calibrated::control(key, z, s.stun)
                    } else {
                        s.stun
                    } + if key == 33 { z as i32 } else { 0 },
                    critical,
                    repeat: s.repeat,
                    tracking: (key == 43 && k == j) || (timed && key == 7),
                    lifesteal: s.lifesteal,
                    spill: key == 14 || (calibrated && key == 51),
                    shred: key == 43,
                    weaken: key == 6,
                    slow: matches!(key, 11 | 68),
                    ignite: key == 15,
                    ..Hit::new(i, k, raw, !s.physical)
                };
                let delay = if timed {
                    match key {
                        // Two overhead wing contacts observed 1.4 and 1.65
                        // seconds after reset. This includes the wind-up.
                        40 if calibrated => 6,
                        70 if calibrated && z == 2 => 4,
                        3 | 21 => 1,
                        7 | 9 | 20 => 2,
                        18 => 4,
                        13 => (self.dist(i, j) + 2) / 3,
                        _ => s.delay + step * 4 * s.duration / n,
                    }
                } else {
                    s.delay + step * 4 * s.duration / n
                };
                if encore > 0 && matches!(key, 11 | 18 | 69) {
                    let extra =
                        (if n == 1 { total } else { Amount::points(raw) }).ratio(encore, 100);
                    if extra.whole() > 0 {
                        self.queue(
                            Hit {
                                raw: extra.whole(),
                                remainder: extra.fraction(),
                                ..h
                            },
                            delay + 1,
                        );
                    }
                }
                match key {
                    7 => self.burst(h, delay, 3),
                    9 => self.burst(h, delay, 2),
                    _ => self.queue(h, delay),
                }
            }
        }
    }
    pub(super) fn periodic(&mut self, i: usize) {
        if self.model == Model::Calibrated && self.units[i].study.is_some() {
            self.lasting_effects(i);
            self.virus_tick(i);
            self.units[i].legendary_tick(self.now);
            if self.units[i].key == 93 {
                self.units[i].convert_music()
            }
            let u = &mut self.units[i];
            if let Some(s) = &mut u.study {
                if !s.personal.discs.is_empty() && s.personal.next_disc <= self.now {
                    s.personal.next_disc = self.now + 4;
                    u.resist -= s.personal.discs.len() as i32;
                }
            }
            if self.units[i].key == 57 {
                self.sword_rain(i, self.now);
            }
        }
        let t = self.now;
        let side = self.side(i);
        let u = &mut self.units[i];
        let (key, z, p) = (u.key, u.tier, u.power);
        if u.support_end > 0 && u.support_end <= t {
            u.support_end = 0;
            u.support = 0
        }
        if matches!(key, 5 | 26) && u.heal_next == t && t <= u.boost_end {
            let halves = key == 26 && self.model == Model::Calibrated;
            u.heal_next += if halves { 2 } else { 4 };
            if key == 5 {
                u.heal(u.ranked([35, 45, 60, 85]) * p / 100 + u.max / 100, t)
            } else {
                let pulse = |base| {
                    let per_second = mul_div(base, p, 100);
                    if halves {
                        (per_second + i32::from((u.boost_end - t) % 4 == 0)) / 2
                    } else {
                        per_second
                    }
                };
                let friend = pulse(u.ranked([20, 30, 50, 75]));
                u.heal(pulse(u.ranked([100, 130, 225, 335])), t);
                for k in self.available(side) {
                    if k != i && self.dist(i, k) <= 2 {
                        self.units[k].heal(friend, t)
                    }
                }
            }
        }
        if key == 81 && self.model == Model::Calibrated {
            if t % 4 == 0 {
                let pct = 100 + self.units[i].casts * [30, 30, 200][z];
                let amount = mul_div(mul_div([120, 180, 1500][z], p, 100), pct, 100);
                let range = (1 + pct / 200).min(4);
                for k in self.available(1 - side) {
                    if self.dist(i, k) <= range {
                        self.queue(Hit::new(i, k, amount, true), 0);
                    }
                }
            }
        } else if key == 81 && t % 4 == 0 {
            for k in self.available(1 - side) {
                if self.dist(i, k) <= 1 {
                    self.queue(Hit::new(i, k, [120, 180, 1500][z] * p / 100, true), 0)
                }
            }
        } else if key == 93 && t % 12 == 0 {
            let pulse = if self.units[i].traits().feature == crate::study::lineup::Band::Kda {
                [22, 22, 92]
            } else {
                [30, 30, 100]
            };
            self.units[i].gain(pulse[z] * 100, t);
            for k in self
                .nearest(i, &self.available(1 - side))
                .into_iter()
                .take([3, 3, 10][z])
            {
                self.queue(Hit::new(i, k, [120, 180, 1000][z] * p / 100, true), 0)
            }
            let mut allies = self.available(side);
            allies.sort_by_key(|&k| ratio(&self.units[k]).to_bits());
            for k in allies.into_iter().take([2, 2, 5][z]) {
                let life = if self.model == Model::Calibrated {
                    calibrated::shield_ticks(key, z, true)
                } else {
                    16
                };
                self.units[k].protect_for([40, 65, 9999][z] * p / 100, t, life)
            }
        }
    }
}
