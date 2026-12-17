use super::{heroes::Technique, *};

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) enum Allocation {
    #[default]
    Single,
    Beam,
    Channel(i32, u16),
    Field,
    Vortex(i32),
    Fixed(u8),
    Zone(u8, i32),
    Splash(i32),
    Split(i32),
    Cut(i32),
    Pinball(i32, u16, u8),
    Crosscut(i32),
    Falloff(u8, i32),
    Chase(u8),
    Band,
    Chorus,
    Feathers(i32),
    Speakers,
    Global,
    Aura(i32),
    Dive,
    Flower(u8),
    Spotlight,
    Laser,
    Fan(u8),
    Projectile(u8, u8),
}

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) enum Motion {
    #[default]
    None,
    Teleport,
    Fragment,
    Pursue,
    LaserDash,
    Strafe,
    Sweep,
    SweepHit,
    Siphon,
    Steal,
    Feather,
    Return,
    Cross,
    Captivate,
    Infect,
    Heavy,
    Pull,
    Finisher,
    Nail,
    Pounce,
}
#[derive(Default, Clone, Copy)]
pub(super) struct Hit {
    pub trigger: Trigger,
    pub basic: bool,
    pub critical: bool,
    pub motion: Motion,
    pub technique: Technique,
    pub launch: i32,
    pub no_mana: bool,
    pub allocate: Allocation,
    pub src: usize,
    pub dst: usize,
    pub raw: i32,
    // Fractional part of a calibrated packet in 1/10,000 points.
    pub remainder: i32,
    pub school: School,
    pub stun: i32,
    pub repeat: i32,
    pub tracking: bool,
    pub lifesteal: i32,
    pub spill: bool,
    pub shred: bool,
    pub ignite: bool,
    pub slow: bool,
    pub weaken: bool,
}
#[derive(Default)]
pub(super) struct ImpactBuffers {
    sources: Vec<usize>,
    heals: Vec<Recovery>,
}
enum Recovery {
    OnAttack(usize, i32),
    Drain(usize, i32, i32),
}

impl Hit {
    pub(super) fn with_amount(mut self, amount: crate::study::calibrated::Amount) -> Self {
        self.raw = amount.whole();
        self.remainder = amount.fraction();
        self
    }
    fn scale_packet(&mut self, percent: i32) {
        let scaled =
            (i64::from(self.raw) * 10_000 + i64::from(self.remainder)) * i64::from(percent);
        self.raw = (scaled / 1_000_000) as i32;
        self.remainder = (scaled / 100 % 10_000) as i32;
    }
    pub fn new(src: usize, dst: usize, raw: i32, magic: bool) -> Self {
        Self {
            src,
            dst,
            raw,
            school: if magic {
                School::Magic
            } else {
                School::Physical
            },
            ..Self::default()
        }
    }
}

impl Fight {
    pub(super) fn refresh(&mut self, side: usize) {
        if self.sides[side]
            .iter()
            .any(|&i| self.units[i].hp > 0 && self.units[i].guards_side(self.model))
        {
            return;
        }
        for &i in &self.sides[side] {
            let u = &mut self.units[i];
            u.armor -= u.aura;
            u.resist -= u.aura;
            u.aura = 0
        }
    }
    #[cfg(test)]
    pub(super) fn settle(&mut self, mut hits: Vec<Hit>) {
        self.settle_batch(&mut hits, &mut ImpactBuffers::default());
    }
    pub(super) fn settle_batch(&mut self, hits: &mut Vec<Hit>, buffers: &mut ImpactBuffers) {
        if hits.is_empty() {
            return;
        }
        // Empty travel steps must not consume impact RNG or trigger equipment.
        if self.model == Model::Calibrated {
            hits.retain_mut(|hit| {
                // A leap that was interrupted before the landing tick never
                // connects. Alive at tick start still allows a trade.
                if hit.trigger == Trigger::Cast
                    && self.units[hit.src].key == 21
                    && self.units[hit.src].hp <= 0
                {
                    return false;
                }
                self.advance_projectile(hit)
            });
            if hits.is_empty() {
                return;
            }
        }
        if hits.len() > 1 {
            let sources = &mut buffers.sources;
            sources.clear();
            sources.extend(hits.iter().map(|h| h.src));
            sources.sort_unstable_by_key(|&i| self.slot[i]);
            sources.dedup();
            if sources.len() > 1 {
                self.impacts.shuffle(sources);
                let mut priority = [0u8; entities::MAX_ACTORS];
                for (rank, &i) in sources.iter().enumerate() {
                    priority[i] = rank as u8
                }
                hits.sort_by_key(|h| priority[h.src])
            }
        }
        if self.has_stoneplate {
            // Count once so the entire batch sees the same defenses, even after a kill.
            let mut focus = [0; entities::MAX_ACTORS];
            for unit in &self.units {
                if let Some(j) = unit.target {
                    focus[j] += i32::from(unit.hp > 0);
                }
            }
            for (i, unit) in self.units.iter_mut().enumerate() {
                if let Some(study) = &mut unit.study {
                    study.focus_armor = focus[i] * study.stoneplates * 10;
                }
            }
        }
        // Defer aura loss and healing until all simultaneous packets have landed.
        let mut refresh = [false; 2];
        let mut heals = std::mem::take(&mut buffers.heals);
        for mut hit in hits.drain(..) {
            if hit.allocate == Allocation::Laser {
                if self.units[hit.src].hp <= 0 {
                    continue;
                }
                let foes = self.available(self.side(hit.dst));
                let Some(j) = self.units[hit.src]
                    .target
                    .filter(|j| foes.contains(j))
                    .or_else(|| foes.contains(&hit.dst).then_some(hit.dst))
                    .or_else(|| self.nearest(hit.src, &foes).into_iter().next())
                else {
                    continue;
                };
                hit.dst = j;
                if hit.motion == Motion::LaserDash {
                    self.strafe(hit.src, j);
                }
            }
            if let Allocation::Chase(cell) = hit.allocate {
                for h in self.chase(hit, cell as usize) {
                    self.resolve(h, &mut refresh, &mut heals);
                }
                continue;
            }
            if hit.allocate == Allocation::Chorus {
                self.chorus(hit.src);
                continue;
            }
            if let Allocation::Feathers(count) = hit.allocate {
                for h in self.feathers(hit, count) {
                    self.resolve(h, &mut refresh, &mut heals)
                }
                continue;
            }
            if let Allocation::Cut(pool) = hit.allocate {
                for h in self.scissor_line(hit, pool) {
                    self.resolve(h, &mut refresh, &mut heals);
                }
                continue;
            }
            if let Allocation::Pinball(raw, frac, step) = hit.allocate {
                let floor = crate::study::calibrated::Amount::from_parts(raw, i32::from(frac));
                if let Some(h) = self.pinball(hit, floor, step) {
                    self.resolve(h, &mut refresh, &mut heals);
                }
                continue;
            }
            if let Allocation::Crosscut(splash) = hit.allocate {
                for h in self.x_slash(hit, splash) {
                    self.resolve(h, &mut refresh, &mut heals);
                }
                continue;
            }
            match hit.motion {
                Motion::Pull
                    if self.units[hit.src].hp > 0
                        && self.units[hit.dst].hp > 0
                        && self.units[hit.dst].susceptible(self.now) =>
                {
                    self.land(hit.dst, hit.src);
                }
                Motion::Pursue => {
                    if self.units[hit.src].hp > 0 && self.units[hit.dst].hp > 0 {
                        self.land(hit.src, hit.dst);
                    }
                    continue;
                }
                Motion::Siphon => {
                    self.siphon(hit);
                    continue;
                }
                Motion::Cross => {
                    self.cross_target(hit.src, hit.dst);
                }
                Motion::Return => {
                    let v = &mut self.units[hit.src];
                    if v.hp > 0 {
                        v.armor += 5;
                        v.resist += 5;
                    }
                    continue;
                }
                Motion::SweepHit if self.units[hit.src].hp > 0 => self.sweep(hit.src, hit.dst),
                _ => (),
            }
            if hit.motion == Motion::Sweep {
                self.sweep(hit.src, hit.dst);
                continue;
            }
            if hit.motion == Motion::Strafe {
                self.strafe(hit.src, hit.dst);
                continue;
            }
            if let Allocation::Vortex(pool) = hit.allocate {
                for part in self.start_record(hit, pool) {
                    self.resolve(part, &mut refresh, &mut heals);
                }
                continue;
            }
            if hit.allocate == Allocation::Dive {
                for part in self.dive_impact(hit) {
                    self.resolve(part, &mut refresh, &mut heals);
                }
                continue;
            }
            if matches!(
                hit.technique,
                Technique::Storm | Technique::Leap | Technique::Rescue
            ) {
                for part in self.hero_arrival(hit) {
                    self.resolve(part, &mut refresh, &mut heals);
                }
            } else if hit.allocate == Allocation::Single {
                self.resolve(hit, &mut refresh, &mut heals)
            } else {
                for part in self.allocate_at_contact(hit) {
                    self.resolve(part, &mut refresh, &mut heals);
                }
            }
        }
        for (side, dirty) in refresh.into_iter().enumerate() {
            if dirty {
                self.refresh(side)
            }
        }
        for recovery in heals.drain(..) {
            let (i, actual, steal) = match recovery {
                Recovery::OnAttack(i, amount) => {
                    if !self.units[i].fading {
                        self.units[i].heal(amount, self.now);
                    }
                    continue;
                }
                Recovery::Drain(i, actual, steal) => (i, actual, steal),
            };
            let radiant = self.units[i].wears(Gear::RadiantGunblade);
            if self.units[i].wears(Gear::Gunblade) || radiant {
                let allies = self.available(self.side(i));
                let mut ranked = allies;
                ranked.sort_by_key(|&j| {
                    let v = &self.units[j];
                    (i64::from(v.hp) * (1_i64 << 40) / i64::from(v.max), v.tie)
                });
                let grant = actual * if radiant { 2 } else { 1 } / 5;
                if let Some(&j) = ranked.first() {
                    self.units[j].heal(grant, self.now);
                }
                if self.buffs[self.side(i)].armed() && ranked.len() >= 2 {
                    self.units[ranked[1]].heal(grant * 3 / 4, self.now);
                }
            }
            let u = &mut self.units[i];
            let drain = steal + u.vamp + u.hand_drain() + u.missing * (2 * u.max - u.hp) / u.max;
            u.heal(actual * drain / 100, self.now);
        }
        buffers.heals = heals;
    }
    // Freeze the full recipient list for one budget before resolving the
    // first packet. Death and movement affect later contacts independently.
    pub(super) fn allocate_at_contact(&self, h: Hit) -> Vec<Hit> {
        let foes = self.available(self.side(h.dst));
        if foes.is_empty() {
            return Vec::new();
        }
        let packet = |dst, raw| Hit {
            dst,
            raw,
            allocate: Allocation::Single,
            ..h
        };
        let closest =
            |origin: usize, j: usize| (radius(origin, self.units[j].cell), self.units[j].tie);
        if let Allocation::Zone(_, size) | Allocation::Splash(size) | Allocation::Split(size) =
            h.allocate
        {
            let cell = if let Allocation::Zone(c, _) = h.allocate {
                c as usize
            } else {
                self.units[h.dst].cell
            };
            let mut near = foes
                .into_iter()
                .filter(|&k| DIST[cell][self.units[k].cell] <= size)
                .collect::<Vec<_>>();
            near.sort_by_key(|&k| closest(cell, k));
            let n = near.len() as i32;
            return near
                .into_iter()
                .enumerate()
                .filter_map(|(idx, k)| {
                    let value = if matches!(h.allocate, Allocation::Split(_)) {
                        h.raw / n + i32::from((idx as i32) < h.raw % n)
                    } else {
                        h.raw
                    };
                    (value > 0).then(|| packet(k, value))
                })
                .collect();
        }
        if let Allocation::Falloff(cell, pct) = h.allocate {
            return foes
                .into_iter()
                .filter_map(|j| {
                    let d = DIST[cell as usize][self.units[j].cell];
                    if pct == 20 && d > 3 {
                        return None;
                    }
                    let raw = crate::unit::mul_div(h.raw, 100 - pct * d, 100);
                    (raw > 0).then(|| packet(j, raw))
                })
                .collect();
        }
        if let Allocation::Fan(cell) = h.allocate {
            return foes
                .into_iter()
                .filter(|&j| {
                    j != h.dst && super::geometry::in_fan(cell as usize, self.units[j].cell)
                })
                .map(|j| packet(j, h.raw))
                .collect();
        }
        if h.allocate == Allocation::Band {
            return self
                .nearest(h.dst, &foes)
                .into_iter()
                .cycle()
                .take(8)
                .map(|k| packet(k, h.raw))
                .collect();
        }
        if h.allocate == Allocation::Global {
            return foes.into_iter().map(|k| packet(k, h.raw)).collect();
        }
        if h.allocate == Allocation::Speakers {
            if self.units[h.src].hp <= 0 || self.units[h.src].mounted() {
                return vec![];
            }
            return self
                .nearest(h.src, &foes)
                .into_iter()
                .take(3)
                .map(|k| packet(k, h.raw))
                .collect();
        }
        if let Allocation::Aura(distance) = h.allocate {
            if self.units[h.src].hp <= 0 {
                return vec![];
            }
            return foes
                .into_iter()
                .filter(|&k| self.dist(h.src, k) <= distance)
                .map(|k| packet(k, h.raw))
                .collect();
        }
        if h.allocate == Allocation::Laser {
            let start = self.units[h.src].cell;
            let end = self.units[h.dst].cell;
            let mut line = foes
                .into_iter()
                .filter_map(|j| {
                    ray(start, end, self.units[j].cell).map(|d| (d, self.units[j].tie, j))
                })
                .collect::<Vec<_>>();
            line.sort_unstable();
            return line.into_iter().map(|(_, _, j)| packet(j, h.raw)).collect();
        }
        if h.allocate == Allocation::Spotlight {
            let mut near = self.nearest(h.dst, &foes);
            near.retain(|&j| self.dist(h.dst, j) <= 2);
            let count = near.len() as i32;
            return near
                .into_iter()
                .enumerate()
                .map(|(n, j)| packet(j, h.raw / count + i32::from((n as i32) < h.raw % count)))
                .collect();
        }
        if let Allocation::Flower(cell) = h.allocate {
            return foes
                .into_iter()
                .filter(|&j| DIST[cell as usize][self.units[j].cell] <= 1)
                .map(|j| packet(j, h.raw))
                .collect();
        }
        if let Allocation::Channel(burst, fraction) = h.allocate {
            if self.units[h.src].hp == 0 {
                return Vec::new();
            }
            let center = if foes.contains(&h.dst) {
                h.dst
            } else {
                self.nearest(h.src, &foes)[0]
            };
            let mut packets = Vec::with_capacity(if burst > 0 { 4 } else { 1 });
            if burst > 0 {
                for j in foes.into_iter().filter(|&j| self.dist(j, center) <= 1) {
                    packets.push(Hit {
                        shred: true,
                        remainder: i32::from(fraction),
                        ..packet(j, burst)
                    });
                }
            }
            packets.push(packet(center, h.raw));
            return packets;
        }
        if h.allocate == Allocation::Beam {
            let first = if foes.contains(&h.dst) {
                h.dst
            } else {
                self.nearest(h.src, &foes)[0]
            };
            let extra = if self.units[h.src].four_star {
                crate::unit::mul_div(h.raw, 610, 1150)
            } else {
                h.raw * 8 / 15
            };
            let second = foes
                .into_iter()
                .filter(|&j| j != first)
                .min_by_key(|&j| closest(self.units[h.src].cell, j));
            return match second {
                Some(second) => vec![packet(first, h.raw), packet(second, extra)],
                None if self.model == Model::Calibrated => vec![packet(first, h.raw)],
                None => vec![packet(first, h.raw + extra)],
            };
        }
        let origin = self.units[h.dst].cell;
        let center = if let Allocation::Fixed(cell) = h.allocate {
            cell as usize
        } else if foes.contains(&h.dst) {
            origin
        } else {
            let j = foes
                .iter()
                .copied()
                .min_by_key(|&j| closest(origin, j))
                .unwrap();
            self.units[j].cell
        };
        let targets = foes
            .into_iter()
            .filter(|&j| DIST[center][self.units[j].cell] <= 1)
            .collect::<Vec<_>>();
        let count = targets.len() as i32;
        targets
            .into_iter()
            .enumerate()
            .filter_map(|(n, j)| {
                let raw = h.raw / count + i32::from((n as i32) < h.raw % count);
                (raw > 0).then_some(packet(j, raw))
            })
            .collect()
    }
    fn resolve(&mut self, mut h: Hit, refresh: &mut [bool; 2], heals: &mut Vec<Recovery>) {
        let t = self.now;
        let i = h.src;
        let mut j = h.dst;
        let side = self.side(j);
        if self.units[j].hp == 0
            || self.units[j].recovery > t
            || (self.has_artifacts && self.units[j].phased(t))
        {
            if !h.tracking || self.units[i].hp == 0 {
                return;
            }
            let Some(&target) = self.nearest(i, &self.available(side)).first() else {
                return;
            };
            j = target;
        }
        if self.protected_rider(j) {
            return;
        }
        if h.motion == Motion::Fragment {
            // Store the actual impact cell. A moving or dying anchor cannot
            // drag this wave around and a child never fragments again.
            if let Some(next) = self.pending.get_mut((t + 1) as usize) {
                let raw = if self.units[i].tier == 2 {
                    h.raw
                } else {
                    crate::unit::mul_div(h.raw, 15, 100)
                };
                next.push(Hit {
                    raw,
                    dst: j,
                    motion: Motion::None,
                    allocate: Allocation::Fan(self.units[j].cell as u8),
                    ..h
                });
            }
        }
        if matches!(h.motion, Motion::Pounce | Motion::Teleport) {
            if self.units[i].hp == 0 || (h.motion == Motion::Pounce && !self.units[i].cougar()) {
                return;
            }
            self.land(i, j);
        }
        if self.model == Model::Calibrated
            && self.teams[1 - side].paint != 0
            && self.painted(1 - side, j)
            && h.school != School::True
        {
            h.scale_packet(110);
        }
        // Redirect the damage packet to a living sacrifice. Acquisition,
        // jump position and control remain attached to the original holder.
        let primary = j;
        if j < self.ordinary {
            if let Some(k) = self.teams[side].sacrifice.filter(|&k| self.units[k].hp > 0) {
                if h.stun > 0 && self.units[j].susceptible(t) {
                    let target = &mut self.units[j];
                    target.stun = target.stun.max(t + round(h.stun * target.sustain).max(1));
                }
                h.stun = 0;
                j = k;
            }
        }
        let aura = self.has_equipment_auras
            && h.school != School::True
            && self.resistance_aura(j, h.school == School::Magic);
        let concealed = self.model == Model::Calibrated
            && self.units[j].key == 39
            && t < 60
            && self.sides[side]
                .iter()
                .filter(|&&idx| idx != j && self.units[idx].hp > 0)
                .take(3)
                .count()
                == 3;
        let relay = self.teams[side].link.and_then(|(mel, rell)| {
            (mel == j
                && self.units[rell].hp > 0
                && self.units[rell].recovery <= t
                && !self.units[rell].phased(t)
                && t < LIMIT)
                .then_some(rell)
        });
        if i >= self.ordinary && self.units[i].key == 91 && h.school != School::True {
            h.scale_packet(30);
        }
        let mist = self.in_mist(side, j);
        let [u, v] = self.units.get_disjoint_mut([i, j]).unwrap();
        if self.model == Model::Calibrated && h.trigger == Trigger::Cast && u.key == 60 {
            let stacks = v
                .study
                .as_ref()
                .map_or(0, |s| i32::from(s.personal.blue_notes));
            h.raw = crate::unit::mul_div(h.raw, 100 + 5 * (stacks / 3), 100);
        }
        let result = super::defense::Impact {
            model: self.model,
            tick: t,
            overtime: self.ot,
            aura,
            target: j,
            concealed,
            mist,
        }
        .mitigate(u, v, h);
        let transferred = if let Some(k) = relay {
            let portion = crate::unit::mul_div(result.damage, 70, 100);
            if portion > 0 {
                self.pending[t as usize + 1].push(Hit {
                    school: School::True,
                    launch: t,
                    ..Hit::new(i, k, portion, false)
                });
            }
            portion
        } else {
            0
        };
        let (raw, damage) = (result.raw, result.damage - transferred);
        let burns = u
            .study
            .as_ref()
            .map_or(0, |s| s.burn)
            .max(16 * i32::from(h.ignite));
        if h.school != School::True && burns > 0 {
            let radiant = u.wears(Gear::RadiantRedBuff) || u.wears(Gear::RadiantMorello);
            v.ignite(i, t, burns, radiant);
        }
        if self.model == Model::Calibrated && u.key == 85 && (h.basic || h.motion == Motion::Infect)
        {
            v.infect(
                i,
                crate::unit::mul_div([85, 130, 1337][u.tier], u.power, 100),
                t,
            );
        }
        if h.weaken {
            let until = t + if self.model == Model::Calibrated && u.key == 53 {
                16
            } else {
                20
            };
            v.weaken = v.weaken.max(until);
        }
        if self.model == Model::Calibrated && h.trigger == Trigger::Cast && damage > 0 {
            if h.motion == Motion::Steal {
                v.armor -= 5;
                v.resist -= 5;
                if let Some(q) = self.pending.get_mut((t + 2) as usize) {
                    q.push(Hit {
                        motion: Motion::Return,
                        ..h
                    });
                }
            } else if h.motion == Motion::Feather {
                v.armor -= 1;
            }
            match u.key {
                58 => v.resist -= 4,
                60 => {
                    v.study
                        .get_or_insert_with(Default::default)
                        .personal
                        .blue_notes += 1
                }
                _ => (),
            }
        }
        if h.slow && v.susceptible(t) && !v.wears(Gear::Mittens) {
            v.slow = t + if self.model == Model::Calibrated {
                round(16 * v.sustain).max(1)
            } else {
                16
            }
        }
        let blocked = v.shield.min(damage);
        v.absorbed += blocked;
        v.shield -= blocked;
        if let Some(s) = &mut v.study {
            s.reserved = s.reserved.min(v.shield);
            s.benefits.barrier = s.benefits.barrier.min(v.shield - s.reserved);
            s.items.temporary = s
                .items
                .temporary
                .min(v.shield - s.reserved - s.benefits.barrier);
            s.items.decaying = s
                .items
                .decaying
                .min(v.shield - s.reserved - s.benefits.barrier - s.items.temporary);
            s.traits.song_shield = s.traits.song_shield.min(
                v.shield - s.reserved - s.benefits.barrier - s.items.temporary - s.items.decaying,
            );
        }
        let deferred = if self.has_artifacts {
            v.defer_hit(damage - blocked, t, i)
        } else {
            0
        };
        let actual = v.hp.min(damage - blocked - deferred);
        v.hp -= actual;
        if v.key == entities::DUMMY && self.teams[side].pinata {
            let counter = &mut v.study.as_mut().unwrap().personal.dummy_damage;
            *counter += actual;
            self.teams[side].counters.pinata_gold += *counter / 700;
            *counter %= 700;
        }
        if v.hp > 0 && 2 * v.hp < v.max {
            if let Some(s) = v.study.as_mut().filter(|s| s.triggers.plot_armor) {
                v.armor += 30;
                v.resist += 30;
                s.triggers.plot_armor = false;
            }
        }
        if v.key == 63
            && self.model == Model::Calibrated
            && v.hp > 0
            && h.trigger != Trigger::Effect
            && h.school != School::True
        {
            v.roll_guard(t);
        }
        if v.key == 3 && v.hp > 0 && v.hp * 10 <= 7 * v.max && v.selected() {
            let s = v.study.as_mut().unwrap();
            if !s.transformed {
                s.transformed = true;
                // Duration in ticks is provisional. This hit cannot hide
                // the unit from another action already chosen this tick.
                if self.model == Model::Calibrated {
                    s.personal.untargetable = t + 1..t + 3;
                }
            }
        }
        if h.motion == Motion::Heavy {
            if u.mark == Some(j) {
                if let Some(q) = self.pending.get_mut((t + 1) as usize) {
                    q.push(Hit {
                        school: School::True,
                        launch: t,
                        ..Hit::new(i, j, h.raw * 4 + h.remainder * 4 / 10_000, false)
                    });
                }
            } else {
                u.mark = Some(j);
            }
        }
        if h.motion == Motion::Nail {
            let effects = u.study.get_or_insert_with(Default::default);
            effects
                .nails
                .get_or_insert_with(|| Box::new([0; entities::MAX_ACTORS]))[j] += 1;
        }
        u.dealt += actual;
        // A swing heals on connection, even into a shield. Do not heal
        // during wind-up or for a projectile lost before contact.
        if self.model == Model::Calibrated && h.basic && u.key == 8 && !u.hero && !u.fading {
            let amount = (u.ranked([12, 16, 25, 34]) * u.power + u.max) / 100;
            heals.push(Recovery::OnAttack(i, amount));
        }
        if actual > 0 {
            u.victims |= 1 << j;
            if v.key == 38 && v.hp > 0 {
                let pool = actual * 30 / 100;
                for k in 1..=4 {
                    v.rewind
                        .push((t + k * 4, pool * k / 4 - pool * (k - 1) / 4))
                }
            }
            let wit = if h.school == School::Magic && u.wears(Gear::WitsEnd) {
                25
            } else {
                0
            };
            if h.lifesteal + u.vamp + u.missing + wit > 0 {
                heals.push(Recovery::Drain(i, actual, h.lifesteal + wit))
            }
        }
        if actual > 0 && v.study.is_some() {
            v.stack_titan();
        }
        if self.has_artifacts
            && actual > 0
            && h.school == School::Magic
            && u.wears(Gear::BlightingJewel)
        {
            let ticks = u.artifact_mut().unwrap().jewels.as_mut().unwrap();
            if h.trigger != Trigger::Effect || t >= ticks[j] {
                ticks[j] = t + 2;
                if v.resist <= 0 {
                    u.gain(200, t);
                } else {
                    v.resist = (v.resist - 3).max(0);
                }
            }
        }
        if h.stun > 0 && v.susceptible(t) {
            if u.wears(Gear::HorizonFocus) && v.hp > 0 {
                if let Some(q) = self.pending.get_mut(t as usize + 1) {
                    q.push(Hit {
                        launch: t,
                        ..Hit::new(i, j, v.max * 30 / 100, true)
                    });
                }
            }
            v.stun = v.stun.max(t + round(h.stun * v.sustain).max(1))
        }
        if let Some(log) = &mut self.ledger {
            let contact = Contact {
                critical: h.critical,
                launched: h.launch,
                tick: t,
                source: i,
                target: j,
                trigger: h.trigger,
                displayed: result.displayed,
                absorbed: blocked,
                hp_lost: actual,
                overkill: damage - blocked - actual - deferred,
            };
            if h.trigger != Trigger::Effect {
                log.contacts.push(contact);
            }
            if let Some(steps) = &mut log.damage {
                let mut d = result.record(h, contact);
                d.deferred = deferred;
                d.transferred = transferred;
                d.redirected_from = (j != primary).then_some(primary);
                steps.push(d);
            }
        }
        let grouped = self.model == Model::Cadence && v.mana < v.cap;
        if v.stats().role == Role::Tank && !h.no_mana {
            v.grant((raw + 3 * damage).min(4250), t, true, false)
        }
        let pentakill = self.teams[1 - side].execute > 0 && v.hp * 10 < v.max;
        let collect =
            h.trigger != Trigger::Effect && u.wears(Gear::GoldCollector) && v.hp * 100 < v.max * 12;
        let punch = matches!(h.technique, Technique::Punch(_)) && v.hp * 100 < v.max * 14;
        let slash = h.motion == Motion::Finisher && u.executes(v.hp, v.max);
        let executed = actual > 0 && v.hp > 0 && (pentakill || collect || punch || slash);
        if executed {
            if collect {
                u.artifact_mut().unwrap().executes += 1;
            }
            if let Some(steps) = self.ledger.as_mut().and_then(|log| log.damage.as_mut()) {
                steps.push(DamageRecord::direct(i, j, t, v.hp));
            }
            u.dealt += v.hp;
            v.hp = 0;
        }
        let alive = u.hp > 0;
        if self.model == Model::Calibrated && v.key == 47 && v.hp * 10 <= v.max * 3 {
            v.berserk(t, false);
        }
        if v.key == 53 {
            v.low_guard(t)
        }
        if self.model == Model::Calibrated && v.key == 83 {
            v.mount(t);
        }
        if self.model == Model::Calibrated && v.key == 61 {
            v.change_form();
        }
        let jump = v.hp > 0 && v.hp * 2 < v.max && v.cougar();
        if v.study.is_some() {
            v.emergency(actual, t, grouped);
            self.react(j, h.basic, actual);
        }
        if self.model == Model::Calibrated {
            if self.has_augments {
                self.augment_contact(j, h.basic);
            }
            self.trait_contact(h, j, damage, actual);
            if !self.summons.is_empty() {
                self.rock_contact(i, actual);
            }
        }
        if jump {
            self.jump_back(j);
        }
        if self.model == Model::Calibrated {
            let v = &self.units[j];
            self.mark_contact(h, j, v.hp == 0 && !(v.key == 8 && !v.hero && !v.fading));
            if i < self.ordinary && h.school == School::Physical {
                self.teams[1 - side].counters.physical += actual;
            }
            if j < self.ordinary {
                self.teams[side].counters.taken += actual + blocked;
            }
            let team = &mut self.teams[1 - side];
            if let Some(r) = team.tracker.as_mut() {
                r.damage(
                    i,
                    j,
                    t,
                    actual + blocked,
                    h.school,
                    team.counters.tour.as_mut().unwrap(),
                );
            }
            let defending = &mut self.teams[side];
            if let Some(r) = defending.tracker.as_ref() {
                r.mitigate(
                    j,
                    (result.raw - result.damage).max(0) + blocked,
                    defending.counters.tour.as_mut().unwrap(),
                );
            }
            self.track_impact(i, j, actual, blocked);
            if actual > 0 && self.teams[1 - side].finisher {
                self.check_finisher(side, j);
            }
            if self.units[i].key == 69 && h.trigger == Trigger::Cast && damage > 0 {
                self.disc(i, j, h.raw);
            }
        }
        let v = &mut self.units[j];
        if v.hp > 0 {
            return;
        }
        if v.key == 8 && !v.hero && !v.fading {
            v.fading = true;
            v.recovery = t + 4;
            v.hp = v.max;
            v.tempo += v.stats().speed;
            v.stun = 0;
            return;
        }
        if v.aura > 0 && v.guards_side(self.model) {
            refresh[side] = true
        }
        if self.model == Model::Calibrated
            && alive
            && self.units[i].key == 25
            && h.trigger == Trigger::Cast
        {
            // Explicit kill refund, even if the beam arrives during mana lock.
            let caster = &mut self.units[i];
            caster.mana = caster.cap.min(caster.mana + 8);
        }
        if alive && self.model == Model::Calibrated && self.units[i].key == 54 {
            self.units[i].charges += 1;
            self.units[i].extra_speed = round(self.units[i].stats().speed * 125);
        }
        if alive && self.units[i].wears(Gear::ArcanistEmblem) {
            let caster = &mut self.units[i];
            caster.mana = caster.cap.min(caster.mana + 10);
        }
        let excess = damage - blocked - actual - deferred;
        if self.model == Model::Calibrated {
            if h.technique != Technique::None {
                self.hero_kill(h, j);
            }
            if j < self.ordinary
                && self.units[i]
                    .study
                    .as_ref()
                    .is_some_and(|s| s.personal.contract)
            {
                self.teams[1 - side].counters.contract_kills += 1;
            }
            if j < self.ordinary {
                let c = &mut self.teams[1 - side].counters;
                c.first_victim.get_or_insert(self.units[j].key);
                if let Some(r) = self.teams[1 - side].tracker.as_mut() {
                    r.death(i, j, t, c.tour.as_mut().unwrap());
                }
                if i < self.ordinary {
                    let chance = self.units[i]
                        .study
                        .as_ref()
                        .map_or(0, |s| s.personal.mix_gold);
                    // A dedicated source/victim stream has no effect on
                    // attacks, target tie breaks or the opponent's economy.
                    if chance > 0
                        && stream(self.key, 11, self.slot[i] * 128 + self.slot[j]).below(10000)
                            < chance as usize
                    {
                        c.mix_gold += crate::study::mix::payout(self.stage);
                    }
                }
                if i < self.ordinary && self.teams[1 - side].solo {
                    c.solo_kills += 1;
                }
                c.executions += u16::from(executed && pentakill);
            }
            self.on_final_death(side, j);
        }
        if self.has_artifacts {
            self.artifact_death(i, j, excess);
        }
        if alive && (h.repeat > 0 || (h.spill && excess > 0)) {
            let remaining = self.available(side);
            if remaining.is_empty() {
                return;
            }
            if h.spill && self.model == Model::Calibrated && self.units[i].key == 51 {
                self.spotlight_overflow(
                    i,
                    j,
                    &remaining,
                    crate::unit::mul_div(h.raw, excess, damage),
                );
            } else if h.spill {
                let dst = remaining
                    .into_iter()
                    .min_by_key(|&k| (self.dist(j, k), self.units[k].tie))
                    .unwrap();
                let amount = (i64::from(h.raw) * i64::from(excess) / i64::from(damage)) as i32;
                self.queue(Hit::new(i, dst, amount, h.school == School::Magic), 1);
            } else {
                let dst = self.nearest(i, &remaining)[0];
                self.queue(
                    Hit::new(i, dst, h.raw * h.repeat / 100, h.school == School::Magic),
                    4,
                )
            }
        }
    }
}
