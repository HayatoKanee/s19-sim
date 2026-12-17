//! Multi-cast and delayed attacks of the calibrated roster.
use super::{
    hits::{Allocation, Motion},
    *,
};
use crate::{grid::center, study::calibrated::Amount, unit::mul_div};
use std::cmp::Reverse;

impl Fight {
    pub(super) fn legends(&mut self, i: usize, j: usize, foes: &[usize], critical: bool) {
        let u = &self.units[i];
        let (key, z, p, casts) = (u.key, u.tier, u.power, u.casts);
        let scale = |value| {
            if critical {
                mul_div(value, u.crit_percent(), 100)
            } else {
                value
            }
        };
        let magic = |value| scale(mul_div(value, p, 100));
        let rolled = |v: Amount| {
            if critical {
                v.ratio(u.crit_percent(), 100)
            } else {
                v
            }
        };
        match key {
            75 => {
                let hit = magic([90, 135, 4000][z]);
                let pool = magic([870, 1375, 8000][z]);
                self.queue(
                    Hit {
                        critical,
                        allocate: Allocation::Cut(pool),
                        ..Hit::new(i, j, hit, true)
                    },
                    6,
                );
            }
            76 => {
                let hit = magic([155, 250, 9999][z]);
                let pool = magic([1950, 3000, 9000][z]);
                for k in self.nearest(i, foes).into_iter().take(3) {
                    self.queue(
                        Hit {
                            critical,
                            ..Hit::new(i, k, hit, true)
                        },
                        1,
                    );
                }
                if casts == if z == 2 { 1 } else { 4 } {
                    for n in 0..45 {
                        if self.now + 4 * (n + 1) > LIMIT {
                            break;
                        }
                        let value = pool * (n + 1) / 45 - pool * n / 45;
                        self.queue(
                            Hit {
                                critical,
                                allocate: Allocation::Global,
                                ..Hit::new(i, j, value, true)
                            },
                            4 * (n + 1),
                        );
                    }
                }
            }
            77 => {
                let n = if z == 2 { 99 } else { 1 + casts };
                let base = rolled(u.mixed_amount([200, 320, 9900, 0], [15, 20, 660, 0]));
                let parts = [base, base.ratio(135, 100), base.ratio(225, 100)];
                for idx in 0..n {
                    let attack = idx % 3;
                    let raw = parts[attack as usize];
                    let h = Hit {
                        critical,
                        stun: if attack == 1 { [4, 4, 40][z] } else { 0 },
                        tracking: true,
                        motion: if attack == 2 {
                            Motion::Heavy
                        } else {
                            Motion::None
                        },
                        remainder: raw.fraction(),
                        ..Hit::new(i, j, raw.whole(), false)
                    };
                    let dt = 2 + idx * if z == 2 { 1 } else { 2 };
                    if self.now + dt > LIMIT {
                        break;
                    }
                    self.queue(h, dt);
                    if attack < 2 {
                        for &k in foes {
                            if k != j && self.dist(k, j) <= 2 - attack {
                                let v = raw.ratio(if attack == 0 { 40 } else { 50 }, 100);
                                self.queue(
                                    Hit {
                                        critical,
                                        remainder: v.fraction(),
                                        ..Hit::new(i, k, v.whole(), false)
                                    },
                                    dt,
                                );
                            }
                        }
                    }
                }
            }
            78 => {
                let hit = rolled(u.mixed_amount([150, 225, 1337, 0], [15, 25, 908, 0]));
                let floor = hit.ratio(1, 5);
                self.queue(
                    Hit {
                        critical,
                        tracking: true,
                        allocate: Allocation::Pinball(floor.whole(), floor.fraction() as u16, 0),
                        remainder: hit.fraction(),
                        ..Hit::new(i, j, hit.whole(), false)
                    },
                    u.stats().delay,
                );
            }
            79 => {
                let raw = rolled(Amount::points([100, 150, 800][z]).ratio(p, 100));
                let mut line = self.wide_line(i, j, foes);
                line.sort_by_key(|&k| (self.dist(i, k), self.units[k].tie));
                for (n, k) in line.into_iter().enumerate() {
                    let packet = if n < 4 { raw.ratio(125, 100) } else { raw };
                    self.queue(
                        Hit {
                            critical,
                            motion: if n < 4 { Motion::Pull } else { Motion::None },
                            remainder: packet.fraction(),
                            ..Hit::new(i, k, packet.whole(), true)
                        },
                        6,
                    );
                }
                self.units[i]
                    .study
                    .get_or_insert_with(Default::default)
                    .personal
                    .mace_at = self.now + 6;
            }
            82 => {
                let raw = scale(u.mixed([300, 470, 4000, 0], [0; 4]));
                let splash = scale(u.mixed([90, 135, 800, 0], [0; 4]));
                self.queue(
                    Hit {
                        critical,
                        allocate: Allocation::Crosscut(splash),
                        ..Hit::new(i, j, raw, false)
                    },
                    2,
                );
            }
            83 => {
                let defense =
                    (u.armor + u.resist + 2 * u.study.as_ref().map_or(0, |s| s.focus_armor)).max(0);
                if u.mounted() {
                    let primary = scale(mul_div(defense, [96, 144, 30000][z], 100));
                    let shared = scale(mul_div(defense, [144, 216, 30000][z], 100));
                    self.queue(
                        Hit {
                            critical,
                            motion: Motion::Teleport,
                            ..Hit::new(i, j, primary, true)
                        },
                        4,
                    );
                    self.queue(
                        Hit {
                            critical,
                            allocate: Allocation::Split(2),
                            ..Hit::new(i, j, shared, true)
                        },
                        4,
                    );
                } else {
                    let pulse = scale(mul_div(defense, [80, 120, 1500][z], 100));
                    for n in 1..=4 {
                        self.queue(
                            Hit {
                                critical,
                                allocate: Allocation::Speakers,
                                ..Hit::new(i, j, pulse, true)
                            },
                            4 * n,
                        );
                    }
                }
            }
            _ => unreachable!(),
        }
    }
    pub(super) fn wide_line(&self, i: usize, j: usize, foes: &[usize]) -> Vec<usize> {
        let (x, y) = center(self.units[i].cell);
        let (dx, dy) = center(self.units[j].cell);
        let (dx, dy) = (dx - x, dy - y);
        foes.iter()
            .copied()
            .filter(|&k| {
                let (a, b) = center(self.units[k].cell);
                let (a, b) = (a - x, b - y);
                a * dx + 3 * b * dy > 0
                    && 3 * (dx * b - dy * a).pow(2) <= 4 * (dx * dx + 3 * dy * dy)
            })
            .collect()
    }
    pub(super) fn pinball(&mut self, mut h: Hit, floor: Amount, step: u8) -> Option<Hit> {
        let foes = self.available(self.side(h.dst));
        if !foes.contains(&h.dst) {
            h.dst = *self.nearest(h.dst, &foes).first()?;
        }
        if step < 11 && self.now < LIMIT {
            let j = self
                .nearest(h.dst, &foes)
                .into_iter()
                .find(|&j| j != h.dst)
                .unwrap_or(h.dst);
            let amount = Amount::from_parts(h.raw, h.remainder)
                .ratio(70, 100)
                .max(floor);
            self.pending[self.now as usize + 1].push(Hit {
                dst: j,
                raw: amount.whole(),
                remainder: amount.fraction(),
                allocate: Allocation::Pinball(floor.whole(), floor.fraction() as u16, step + 1),
                ..h
            });
        }
        Some(Hit {
            allocate: Allocation::Single,
            ..h
        })
    }
    pub(super) fn scissor_line(&mut self, h: Hit, pool: i32) -> Vec<Hit> {
        let mut v = self.available(self.side(h.dst));
        v.retain(|&j| self.units[j].cell / 7 == self.units[h.dst].cell / 7);
        v.sort_by_key(|&j| self.units[j].tie);
        let n = v.len() as i32;
        if n <= 1 {
            let u = &mut self.units[h.src];
            u.mana = u.cap.min(u.mana + [50, 50, 200][u.tier]);
        }
        v.into_iter()
            .enumerate()
            .map(|(idx, j)| Hit {
                raw: h.raw + pool / n + i32::from((idx as i32) < pool % n),
                dst: j,
                allocate: Allocation::Single,
                ..h
            })
            .collect()
    }
    pub(super) fn x_slash(&self, h: Hit, splash: i32) -> Vec<Hit> {
        let (x, y) = center(self.units[h.dst].cell);
        self.available(self.side(h.dst))
            .into_iter()
            .filter_map(|k| {
                let (a, b) = center(self.units[k].cell);
                ((x - a).abs() == (y - b).abs() && self.dist(k, h.dst) <= 2).then_some(Hit {
                    dst: k,
                    raw: if k == h.dst { h.raw } else { splash },
                    allocate: Allocation::Single,
                    motion: Motion::Finisher,
                    ..h
                })
            })
            .collect()
    }
    pub(super) fn check_finisher(&mut self, side: usize, j: usize) {
        if self.now == LIMIT || self.units[j].hp <= 0 || self.units[j].recovery > self.now {
            return;
        }
        let (hp, max) = (self.units[j].hp, self.units[j].max);
        for &i in &self.sides[1 - side] {
            let u = &mut self.units[i];
            if u.key != 82 || u.hp <= 0 {
                continue;
            }
            let low = u.executes(hp, max);
            let mask = 1u128 << j;
            let marked = &mut u
                .study
                .get_or_insert_with(Default::default)
                .personal
                .finishers;
            if !low {
                *marked &= !mask;
                continue;
            }
            if *marked & mask != 0 {
                continue;
            }
            *marked |= mask;
            let raw = u.mixed([300, 470, 4000, 0], [0; 4]);
            let splash = u.mixed([90, 135, 800, 0], [0; 4]);
            self.pending[(self.now + 1) as usize].push(Hit {
                launch: self.now,
                trigger: Trigger::Cast,
                allocate: Allocation::Crosscut(splash),
                ..Hit::new(i, j, raw, false)
            });
        }
    }
    pub(super) fn legendary_attacks(&mut self, mut main: Hit, delay: i32) -> Hit {
        let (i, j) = (main.src, main.dst);
        let u = &self.units[i];
        let (key, z, p) = (u.key, u.tier, u.power);
        match key {
            75 => {
                let extra = mul_div([22, 35, 500][z], p, 100);
                for k in self.cone(i, j, &self.available(1 - self.side(i)), 2) {
                    if k != j {
                        self.queue(Hit::new(i, k, extra, true), delay);
                    }
                }
            }
            79 if u.mace() => {
                let raw = mul_div([315, 500, 3000][z], p, 100);
                main.raw = if main.critical {
                    mul_div(raw, u.crit_percent(), 100)
                } else {
                    raw
                };
                main.remainder = 0;
                main.school = School::Magic;
                let other = mul_div([70, 105, 1500][z], p, 100);
                for k in self.available(1 - self.side(i)) {
                    if k != j && self.dist(j, k) <= 2 {
                        self.queue(Hit::new(i, k, other, true), delay);
                    }
                }
            }
            83 if u.mounted() && u.attacks % 3 == 0 => {
                let amount = mul_div((u.armor + u.resist).max(0), [70, 105, 500][z], 100);
                for k in self.through(i, j, &self.available(1 - self.side(i))) {
                    self.queue(Hit::new(i, k, amount, true), delay);
                }
            }
            _ => (),
        }
        main
    }
    pub(super) fn best_cluster(&self, i: usize, foes: &[usize]) -> Option<usize> {
        foes.iter().copied().max_by_key(|&j| {
            let count = foes.iter().filter(|&&k| self.dist(j, k) <= 2).count();
            (count, Reverse(self.dist(i, j)), self.units[j].tie)
        })
    }
}

impl Unit {
    pub(super) fn executes(&self, hp: i32, max: i32) -> bool {
        let cut = 800 + [2, 2, 85][self.tier] * self.power;
        i64::from(hp) * 10000 < i64::from(max) * i64::from(cut)
    }
    pub(super) fn mounted(&self) -> bool {
        self.key == 83 && self.study.as_ref().is_some_and(|s| s.personal.mounted)
    }
    pub(super) fn mace(&self) -> bool {
        self.key == 79 && self.study.as_ref().is_some_and(|s| s.personal.mace)
    }
    pub(super) fn mount(&mut self, t: i32) {
        if self.key != 83 || self.hp <= 0 || self.hp * 2 > self.max || self.mounted() {
            return;
        }
        let p = &mut self.study.get_or_insert_with(Default::default).personal;
        p.mounted = true;
        p.heal_until = t + 6;
        self.cap = (self.cap - 45).max(1);
        self.mana = self.mana.min(self.cap);
    }
    pub(super) fn legendary_tick(&mut self, t: i32) {
        let Some(s) = &mut self.study else {
            return;
        };
        let p = &mut s.personal;
        if self.key == 79 && p.mace_at == t && !p.mace {
            p.mace = true;
            self.vamp += 20;
        }
        if self.key == 83 && p.mounted && p.heal_until >= t {
            let n = p.heal_until - t + 1;
            self.heal((self.max - self.hp + n - 1) / n, t);
        }
    }
}
