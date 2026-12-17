//! Side-wide effects use active members at deployment. Bonus packets carry
//! Effect attribution so they cannot recursively create bounces or casts.
use super::*;
use crate::unit::mul_div;

#[derive(Default)]
pub(super) struct Team {
    pub tracker: Option<Box<super::tours::Tracker>>,
    pub solo: bool,
    pub tower: Option<usize>,
    pub sacrifice: Option<usize>,
    pub pinata: bool,
    pub special: unique::Specials,
    pub wind: Vec<(i32, i32, i32, i32)>,
    pub execute: i32,
    song: usize,
    performer: Option<usize>,
    pub link: Option<(usize, usize)>,
    pub counters: crate::season::quests::Counters,
    pub finisher: bool,
    pub composer: Option<usize>,
    pub paint: u64,
    pub wipe_at: i32,
    pub(super) classical: usize,
    pub rock: usize,
    pub rock_stars: usize,
    pub pentakill: usize,
    pub echo: i32,
}
impl Team {
    pub fn new(
        side: &[usize],
        units: &[Unit],
        team: &[Piece],
        items: &[Vec<Gear>],
        feature: crate::study::lineup::Band,
    ) -> Self {
        let mut c = feature.grouped(team, items, Model::Calibrated);
        let best = |key: usize| {
            side.iter()
                .copied()
                .filter(|&i| units[i].key == key)
                .max_by_key(|&i| (units[i].tier, units[i].max, units[i].tie))
        };
        let mut stars = [0usize; 94];
        let mut rock = [0usize; 94];
        let first = side.iter().copied().min().unwrap_or_default();
        for (n, p) in team.iter().enumerate() {
            let bits = crate::study::lineup::membership(
                p.0,
                items.get(n).map_or(&[], |g| g.as_slice()),
                Model::Calibrated,
            ) | feature.bits(p.0);
            if bits & (1 << 10) != 0 {
                stars[p.0] = stars[p.0].max(p.1);
            }
            if bits & (1 << 13) != 0
                && (units[first + n].stats().has(13) || units[first + n].wears(Gear::RockEmblem))
            {
                rock[p.0] = rock[p.0].max(p.1);
            }
        }
        c[13] = rock.iter().filter(|&&stars| stars > 0).count();
        let performer = side
            .iter()
            .copied()
            .filter(|&i| units[i].traits().song > 0)
            .min_by_key(|&i| units[i].tie);
        Self {
            tracker: None,
            solo: false,
            tower: None,
            sacrifice: None,
            pinata: false,
            special: Default::default(),
            wind: Vec::new(),
            execute: match c[2] {
                7.. => 4,
                5.. => 3,
                3.. => 2,
                _ => 0,
            },
            song: stars.iter().sum(),
            performer,
            link: best(60).zip(best(83)),
            counters: Default::default(),
            finisher: best(82).is_some(),
            composer: None,
            paint: 0,
            wipe_at: 0,
            classical: c[4],
            rock: c[13],
            pentakill: c[2],
            echo: 0,
            rock_stars: rock.iter().sum(),
        }
    }
}
impl Fight {
    pub(super) fn support_items(&mut self) {
        for side in 0..2 {
            for &i in &self.sides[side] {
                let coat = self.units[i].wears(Gear::RanduinsOmen);
                let chalice = self.units[i].wears(Gear::ChaliceOfPower);
                let banner = self.units[i].wears(Gear::ZekesHerald);
                if !(coat || chalice || banner) {
                    continue;
                }
                for &j in &self.sides[side] {
                    let distance = self.dist(i, j);
                    let same_row = self.units[i].cell / 7 == self.units[j].cell / 7;
                    let v = &mut self.units[j];
                    if coat && distance <= 1 {
                        v.armor += 33;
                        v.resist += 33;
                    }
                    if same_row && distance <= 2 {
                        if chalice {
                            v.regen += 1;
                            v.power += 25;
                        }
                        if banner {
                            v.tempo += round(v.stats().speed * 33);
                        }
                    }
                }
            }
        }
    }
    // The opening stat grant is installed before the first action.
    // Record it once here, then only count live units at subsequent pulses.
    fn spotlight_rewards(&mut self, side: usize, t: i32) {
        let track = self.buffs[side].has(Augment::ManagementTrack)
            || self.buffs[side].has(Augment::ManagementTrackPlus);
        for &i in &self.sides[side] {
            if i >= self.ordinary || self.units[i].hp <= 0 {
                continue;
            }
            let rank = self.units[i].traits().manager;
            if rank < 2 {
                continue;
            }
            let counter = &mut self.teams[side].counters;
            counter.spotlight_triggers += 1;
            counter.spotlight_gold += i32::from(rank >= 4);
            if track && stream(self.key, 40 + (t / 20) as u32, self.slot[i]).below(2) == 0 {
                counter.spotlight_gold += 1;
            }
        }
    }
    pub(super) fn team_tick(&mut self, t: i32) {
        for u in &mut self.units {
            if u.hp > 0 && u.study.is_some() {
                u.trait_tick(t);
            }
        }
        for side in 0..2 {
            if t % 20 == 0 {
                self.spotlight_rewards(side, t);
            }
            self.unique_tick(side, t);
            if t > 0 && self.teams[side].wipe_at == t {
                self.clear_paint(side);
            }
            if self.teams[side].song >= 13 {
                if matches!(t, 0 | 32) {
                    for &j in &self.sides[1 - side] {
                        let v = &mut self.units[j];
                        if v.hp > 0 && v.susceptible(t) {
                            v.stun = v.stun.max(t + if t == 0 { 4 } else { 3 });
                        }
                    }
                }
                if self.teams[side].song >= 15 && t > 0 && t % 4 == 0 && t <= 64 {
                    if let Some(i) = self.teams[side].performer {
                        for &j in &self.sides[1 - side] {
                            let raw = self.units[j].max / 100;
                            self.pending[t as usize].push(Hit {
                                launch: t,
                                ..Hit::new(i, j, raw, true)
                            });
                        }
                    }
                }
            }
            if self.teams[side].classical >= 2 && t > 0 {
                if self.teams[side]
                    .special
                    .vampire
                    .is_some_and(|i| self.units[i].hp > 0)
                {
                    for &j in &self.sides[1 - side] {
                        let v = &mut self.units[j];
                        let until = v.burn.max(v.weaken).max(v.slow).max(v.shred).max(v.sunder);
                        if v.hp > 0 && until > t {
                            v.captivate(t + 1)
                        }
                    }
                }
                let seconds = self.sides[1 - side]
                    .iter()
                    .filter(|&&j| {
                        let v = &self.units[j];
                        v.hp > 0 && v.traits().captivated >= t
                    })
                    .count() as i32;
                self.teams[side].counters.captivated_ticks += seconds;
                let bonus = self.teams[side].counters.captivated_ticks / 24;
                for &i in &self.sides[side] {
                    let u = &mut self.units[i];
                    if u.hp <= 0 || u.traits().classical == 0 {
                        continue;
                    }
                    let a = &mut u.study.as_mut().unwrap().traits;
                    u.amp += bonus - a.added_amp;
                    a.added_amp = bonus;
                    if u.key == 62 && t % 24 == 0 {
                        if let Some(j) = self
                            .available(1 - side)
                            .into_iter()
                            .filter(|&j| self.units[j].traits().captivated < t)
                            .max_by_key(|&j| {
                                (
                                    radius(self.units[i].cell, self.units[j].cell),
                                    self.units[j].tie,
                                )
                            })
                        {
                            self.units[j].captivate(t + 48);
                        }
                    }
                }
            }
            // The three-member envelope trails arrive individually on all
            // active members, about 1.75s after each four-second cycle.
            if t >= 23 && (t - 23) % 16 == 0 {
                for &i in &self.sides[side] {
                    let u = &mut self.units[i];
                    if u.hp > 0 && matches!(u.traits().gift, 3 | 4) {
                        u.heal(u.max / 50, t);
                        u.tempo += round(u.stats().speed * 7);
                    }
                }
            }
            if t > 0 && t % 16 == 0 {
                self.teams[side].counters.cheers += self.sides[side]
                    .iter()
                    .filter(|&&i| {
                        let u = &self.units[i];
                        u.hp > 0 && u.traits().gift >= 3
                    })
                    .count() as i32;
                // The higher tiers are still provisional. Give one parcel to a living
                // member, using an isolated draw, independent of observer mode.
                let candidates: Vec<_> = self.sides[side]
                    .iter()
                    .copied()
                    .filter(|&i| self.units[i].hp > 0 && self.units[i].traits().gift >= 5)
                    .collect();
                if let Some(&first) = candidates.first() {
                    let mut r = stream(self.key, 8, self.slot[first]);
                    for _ in 1..t / 16 {
                        r.word();
                    }
                    let i = candidates[r.below(candidates.len())];
                    let u = &mut self.units[i];
                    if u.bonus + 100 > u.power || u.stats().physical {
                        u.bonus += 25;
                    } else {
                        u.power += 25;
                    }
                }
            }
        }
    }
    pub(super) fn team_cast(&mut self, i: usize, foes: &[usize]) {
        let t = self.now;
        if self.units[i].key == 81 {
            self.disco_cast(i)
        }
        let mana = self.units[i].mana.min(self.units[i].cap);
        if i < self.ordinary && !matches!(self.units[i].key, 1 | 55 | 92) {
            let side = self.side(i);
            self.teams[side].counters.mana += mana;
        }
        if self.has_augments {
            self.augment_cast(i, mana);
        }
        if self.units[i].wears(Gear::ManagerEmblem) {
            for &j in &self.sides[self.side(i)] {
                if j < self.ordinary && self.units[j].hp > 0 && self.units[j].traits().manager >= 2
                {
                    self.units[j].gain(mana * 20, t);
                }
            }
        }
        if self.units[i].key == 19 && self.units[i].casts == 0 {
            let stars = self.sides[self.side(i)]
                .iter()
                .filter(|&&k| {
                    let u = &self.units[k];
                    k != i
                        && k < self.ordinary
                        && u.tier == 2
                        && (u.stats().has(10)
                            || u.wears(Gear::KdaEmblem)
                            || u.traits().feature.bits(u.key) & (1 << 10) != 0)
                })
                .count() as i32;
            self.units[i]
                .study
                .get_or_insert_with(Default::default)
                .timers
                .star_allies = stars;
        }
        let u = &mut self.units[i];
        if u.wears(Gear::ProdigyEmblem) {
            let plus = u.max * (mana / 15) / 100;
            u.hp += plus;
            u.max += plus;
        }
        if u.key == 21 && u.traits().edm {
            let power = u.ranked([50, 75, 115, 200]) * u.power / 100;
            let origin = u.cell;
            for goal in self.nearest(i, foes).into_iter().take(2) {
                let mut line: Vec<_> = foes
                    .iter()
                    .filter_map(|&j| {
                        ray(origin, self.units[goal].cell, self.units[j].cell)
                            .map(|p| (p, self.units[j].tie, j))
                    })
                    .collect();
                line.sort_unstable();
                let mut value = power;
                for (_, _, j) in line {
                    if value > 0 {
                        self.queue(Hit::new(i, j, value, true), 1);
                    }
                    value = value * 60 / 100;
                }
            }
        }
    }

    pub(super) fn trait_contact(&mut self, h: Hit, j: usize, damage: i32, actual: i32) {
        let t = self.now;
        let i = h.src;
        let a = self.units[i].traits();
        let side = self.side(i);
        if let Some((mel, rell)) = self.teams[side].link {
            if mel == i && actual > 0 {
                self.units[rell].heal(actual / 4, t);
            }
        }
        if a.classical > 0 && self.units[j].hp > 0 {
            let duration = match (self.units[i].key, h.trigger) {
                (2, Trigger::Cast) => 32,
                (26, Trigger::Cast) if self.units[i].max > self.units[j].max => 12,
                (28, Trigger::Cast) if h.launch + 1 == t => {
                    if (self.units[i].four_star, self.units[i].tier)
                        > (self.units[j].four_star, self.units[j].tier)
                    {
                        24
                    } else {
                        12
                    }
                }
                (30, _) if h.critical => 28,
                (55, Trigger::Attack) => 16,
                (88, Trigger::Cast) if h.motion == super::hits::Motion::Captivate => 12,
                (_, Trigger::Cast) if self.units[i].wears(Gear::ClassicalEmblem) => 12,
                _ => 0,
            };
            if duration > 0 {
                self.units[j].captivate(t + duration);
            }
        }
        if a.prodigy && h.trigger == Trigger::Cast && actual > 0 {
            if let Some(k) = self.available(side).into_iter().min_by_key(|&k| {
                let u = &self.units[k];
                (i64::from(u.hp) * (1 << 32) / i64::from(u.max), u.tie)
            }) {
                self.units[k].heal(actual / 10, t);
            }
        }
        if h.trigger == Trigger::Effect
            || h.school == School::True
            || damage <= 0
            || self.now == LIMIT
        {
            return;
        }
        if a.extra_true > 0 && self.units[j].hp > 0 {
            let bonus = mul_div(damage, a.extra_true, 100);
            if bonus > 0 {
                self.pending[t as usize + 1].push(Hit {
                    launch: t,
                    school: School::True,
                    // A-side bonus shares the parent's mana event. Provisional
                    // pending more isolated tank mana bars.
                    no_mana: true,
                    ..Hit::new(i, j, bonus, false)
                });
            }
        }
        if a.ricochet >= 2 {
            let mut pool = self.available(self.side(j));
            pool.retain(|&k| k != j);
            let mut raw = h.raw;
            let mut origin = j;
            for step in 1..=if a.ricochet >= 4 { 2 } else { 1 } {
                let Some(dst) = pool.iter().copied().min_by_key(|&k| {
                    (
                        radius(self.units[origin].cell, self.units[k].cell),
                        self.units[k].tie,
                    )
                }) else {
                    break;
                };
                raw = mul_div(raw, if a.ricochet >= 3 { 30 } else { 22 }, 100);
                if raw <= 0 {
                    break;
                }
                if let Some(q) = self.pending.get_mut(t as usize + step) {
                    q.push(Hit {
                        launch: t,
                        ..Hit::new(i, dst, raw, h.school == School::Magic)
                    });
                }
                origin = dst;
                pool.retain(|&k| k != dst);
            }
        }
    }
    pub(super) fn trait_death(&mut self, j: usize) {
        let side = 1 - self.side(j);
        if self.teams[side].classical >= 4 && self.units[j].traits().captivated > self.now {
            if self.teams[side].classical >= 6
                && j < self.ordinary
                && stream(self.key, 17, self.slot[j]).below(100) < 15
            {
                let local = if side == 0 { j - self.split } else { j };
                self.teams[side].counters.recruit_slots |= 1 << local;
            }
            if let Some(k) = self
                .available(side)
                .into_iter()
                .filter(|&k| self.units[k].traits().classical > 0)
                .min_by_key(|&k| (self.dist(k, j), self.units[k].tie))
            {
                let amount = self.units[k].max / 10;
                self.units[k].heal(amount, self.now);
            }
        }
    }
}
impl Unit {
    pub(super) fn captivate(&mut self, until: i32) {
        let s = &mut self.study.get_or_insert_with(Default::default).traits;
        s.captivated = s.captivated.max(until);
    }
}
