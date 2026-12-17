//! Item effects with cross-unit dependencies. Extra damage is attributed to
//! the item and cannot enter the first-wave spell or basic attack samples.
use super::*;
use Gear::*;

impl Fight {
    // These drops do not change attack timers. Resolve them on streams
    // independent of critical hits, movement, and the next combat seed.
    pub(super) fn artifact_income(&mut self) {
        for (i, u) in self.units[..self.ordinary].iter_mut().enumerate() {
            let Some(a) = u.artifact_mut() else { continue };
            let draw = |channel, count, pct| {
                if count == 0 {
                    return 0;
                }
                let mut r = stream(self.key, channel, self.slot[i]);
                (0..count).filter(|_| r.below(100) < pct).count() as u16
            };
            a.income.gambler = draw(18, a.swings, 6);
            a.income.collector = draw(19, a.executes, 25);
        }
    }

    pub(super) fn artifact_opening(&mut self) {
        for i in 0..self.units.len() {
            if self.units[i].artifact().is_none() {
                continue;
            }
            let side = self.side(i);
            if self.units[i].wears(Hullcrusher)
                && self.sides[side]
                    .iter()
                    .all(|&k| k == i || self.dist(i, k) > 1)
            {
                let u = &mut self.units[i];
                u.max += 500;
                u.hp += 500;
                u.bonus += 15;
                u.power += 15;
            }
            let u = &mut self.units[i];
            if u.wears(Dawncore) && u.cap > 15 {
                u.cap = (u.cap - 10).max(15);
                u.mana = u.mana.min(u.cap);
            }
            if u.wears(VoidGauntlet) {
                u.artifact_mut().unwrap().stored = u.max * 30 / 100;
            }
            if u.wears(SilvermereDawn) {
                u.charge = 300;
            }
        }
        for i in 0..self.units.len() {
            if !self.units[i].wears(EternalPact) {
                continue;
            }
            let side = self.side(i);
            let bond = self.sides[side]
                .iter()
                .copied()
                .filter(|&j| i != j)
                .max_by_key(|&j| (self.units[j].max, self.units[j].tie));
            self.units[i].artifact_mut().unwrap().bond = bond;
        }
    }

    fn crest(&mut self, i: usize, all: bool) {
        let mut allies = self.available(self.side(i));
        if !all {
            allies.sort_unstable_by_key(|&j| {
                let u = &self.units[j];
                (i64::from(u.hp) * (1 << 32) / i64::from(u.max), u.tie)
            });
            allies.truncate(1);
        }
        let u = &self.units[i];
        let focus = u.study.as_ref().map_or(0, |s| s.focus_armor);
        let value = (u.armor + u.resist + 2 * focus) * 70 / 100;
        for j in allies {
            self.units[j].protect_for(value, self.now, 20);
        }
    }

    pub(super) fn ally_cast(&mut self, i: usize) {
        for &j in &self.sides[self.side(i)] {
            let u = &mut self.units[j];
            if u.hp > 0 && u.artifact().is_some_and(|s| s.bond == Some(i)) {
                u.gain(1000, self.now);
            }
        }
    }

    pub(super) fn artifact_pulls(&mut self) {
        for n in 0..self.order.len() {
            let i = self.order[n];
            let u = &self.units[i];
            if !u.wears(TheIndomitable) || u.hp <= 0 || u.recovery > self.now {
                continue;
            }
            let foes = self.available(1 - self.side(i));
            let Some(j) = u
                .target
                .filter(|k| foes.contains(k))
                .or_else(|| self.nearest(i, &foes).first().copied())
            else {
                continue;
            };
            if self.dist(i, j) <= 1
                || u.artifact().unwrap().pulled == Some(j)
                || !self.units[j].susceptible(self.now)
            {
                continue;
            }
            let vacant = crate::grid::NEIGHBORS[u.cell]
                .iter()
                .copied()
                .filter(|&p| !self.units.iter().any(|x| x.hp > 0 && x.cell == p))
                .min_by_key(|&p| {
                    (
                        radius(p, self.units[j].cell),
                        if self.flip { 55 - p } else { p },
                    )
                });
            if let Some(p) = vacant {
                self.units[j].cell = p;
                self.units[i].target = Some(j);
                self.units[i].artifact_mut().unwrap().pulled = Some(j);
            }
        }
    }
    pub(super) fn artifact_tick(&mut self) {
        let t = self.now;
        for n in 0..self.order.len() {
            let i = self.order[n];
            if self.units[i].artifact().is_none() || self.units[i].hp <= 0 {
                continue;
            }
            if self.units[i].wears(DeathsDefiance) {
                let slot = t as usize % 16;
                let charges = std::mem::take(
                    &mut self.units[i]
                        .artifact_mut()
                        .unwrap()
                        .delayed
                        .as_mut()
                        .unwrap()[slot],
                );
                if !self.units[i].phased(t) {
                    for (source, amount) in charges {
                        let actual = amount.min(self.units[i].hp - 1);
                        if actual == 0 {
                            continue;
                        }
                        self.units[i].hp -= actual;
                        self.units[source].dealt += actual;
                        if let Some(log) = self.ledger.as_mut().and_then(|log| log.damage.as_mut())
                        {
                            log.push(DamageRecord::direct(source, i, t, actual));
                        }
                    }
                }
            }
            self.units[i].artifact_tick(t);
            if t % 12 == 0 && self.units[i].wears(LightshieldCrest) {
                self.crest(i, false);
            }
            if let Some(j) = self.units[i].artifact().unwrap().bond {
                if t % 24 == 0 && self.units[j].hp > 0 {
                    let power = self.units[i].power;
                    self.units[j].protect_for(2 * power, t, 24);
                }
            }
            let dawn = self.units[i].wears(AegisOfDawn);
            let dusk = self.units[i].wears(AegisOfDusk);
            if !(dawn || dusk) || t % (if dawn && dusk { 5 } else { 10 }) != 0 {
                continue;
            }
            for j in self.available(1 - self.side(i)) {
                if self.dist(i, j) > 1 {
                    continue;
                }
                let [u, v] = self.units.get_disjoint_mut([i, j]).unwrap();
                if dawn {
                    let stolen = v.armor.clamp(0, 3);
                    v.armor -= stolen;
                    u.armor += stolen;
                    u.heal(u.armor / 5, t);
                }
                if dusk {
                    let stolen = v.resist.clamp(0, 3);
                    v.resist -= stolen;
                    u.resist += stolen;
                    self.pending[t as usize].push(Hit::new(i, j, u.resist * 18 / 100, true));
                }
            }
        }
    }

    pub(super) fn artifact_target(&mut self, i: usize, j: usize, foes: &[usize]) -> usize {
        if !self.units[i].wears(Fishbones) {
            return j;
        }
        let in_range: Vec<_> = foes
            .iter()
            .copied()
            .filter(|&k| self.dist(i, k) <= self.units[i].reach() && self.may_focus(i, k, false))
            .collect();
        if in_range.is_empty() {
            return j;
        }
        if self.fishbones.is_empty() {
            self.fishbones.resize_with(self.units.len(), || None);
        }
        let r =
            self.fishbones[i].get_or_insert_with(|| Box::new(stream(self.key, 7, self.slot[i])));
        in_range[r.below(in_range.len())]
    }

    fn proc(&mut self, i: usize, j: usize, amount: i32, magic: bool, delay: i32) {
        if amount <= 0 {
            return;
        }
        if let Some(q) = self.pending.get_mut((self.now + delay) as usize) {
            q.push(Hit {
                launch: self.now,
                ..Hit::new(i, j, amount, magic)
            });
        }
    }

    pub(super) fn artifact_attack(&mut self, i: usize, j: usize, delay: i32) {
        let u = &self.units[i];
        let Some(a) = u.artifact() else { return };
        let hp = u.max;
        let statikk = u.wears(StatikkShiv) && u.attacks % 3 == 0;
        let ap = u.power;
        let hydra = u.wears(TitanicHydra);
        let ad_x2 = u.ad_x2();
        // Only endpoints were available in the pinned input. Intermediate
        // stages are a provisional linear interpolation, capped at stage 7.
        let level = self.stage.clamp(2, 7) as i32 - 2;
        if a.empowered {
            self.units[i].artifact_mut().unwrap().empowered = false;
            self.proc(i, j, 200 + 80 * level, true, delay);
        }
        if self.units[i].wears(Gambler) {
            self.units[i].artifact_mut().unwrap().swings += 1;
        }
        if self.units[i].wears(WitsEnd) {
            self.proc(i, j, 25 + 15 * level, true, delay);
        }
        if self.units[i].wears(HellfireHatchet) {
            self.proc(i, j, hp * 3 / 100, false, delay);
        }
        if hydra || statikk {
            let foes = self.nearest(j, &self.available(self.side(j)));
            for (n, k) in foes.into_iter().enumerate() {
                if statikk && n < 6 {
                    self.proc(i, k, 15 + 35 * ap / 100, true, delay);
                }
                if hydra && self.dist(j, k) <= 1 {
                    self.proc(i, k, (hp * 2 + 2 * ad_x2) / 100, false, delay);
                }
            }
        }
    }

    pub(super) fn artifact_death(&mut self, i: usize, j: usize, excess: i32) {
        if self.units[j].wears(LightshieldCrest) {
            self.crest(j, true);
        }
        let side = self.side(j);
        for &k in &self.sides[side] {
            let u = &mut self.units[k];
            if u.hp > 0 && u.artifact().is_some_and(|s| s.bond == Some(j)) {
                u.power += 40;
                u.regen += 10;
                u.artifact_mut().unwrap().bond = None;
            }
        }
        for &k in &self.sides[1 - side] {
            let u = &mut self.units[k];
            if u.hp > 0 && u.artifact().is_some() && (k == i || (u.victims & (1 << j)) != 0) {
                u.artifact_takedown(k == i);
            }
        }
        if self.units[j].wears(VoidGauntlet) {
            let budget = self.units[j].artifact().unwrap().stored;
            let mut targets = self.nearest(j, &self.available(1 - side));
            targets.retain(|&k| self.dist(j, k) <= 4);
            let count = targets.len() as i32;
            for (n, k) in targets.into_iter().enumerate() {
                self.proc(
                    j,
                    k,
                    budget / count + i32::from((n as i32) < budget % count),
                    true,
                    1,
                );
            }
        }
        if self.units[i].wears(LudensTempest) {
            let targets = self.nearest(j, &self.available(side));
            for k in targets.into_iter().take(2) {
                self.proc(i, k, excess + 130, true, 1);
            }
        }
    }
}
