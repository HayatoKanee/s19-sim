//! Secondary state belongs to the original holder or struck unit. Ground
//! zones remember the contact hex even if their owner subsequently moves.
use super::{
    hits::{Allocation, Motion},
    *,
};
use crate::{
    grid::{center, NEIGHBORS},
    unit::mul_div,
};
use std::cmp::Reverse;

impl Fight {
    pub(super) fn exchange(&mut self, i: usize, j: usize, foes: &[usize], critical: bool) {
        let u = &self.units[i];
        let (key, z) = (u.key, u.tier);
        let scaled = |v| {
            if critical {
                mul_div(v, u.crit_percent(), 100)
            } else {
                v
            }
        };
        let magic = |n| scaled(mul_div(n, u.power, 100));
        match key {
            62 => {
                let value = mul_div([50, 75, 1000][z], u.power, 100);
                for k in self.nearest(i, foes).into_iter().take(3) {
                    for n in 0..3 {
                        let amount = value * (n + 1) / 3 - value * n / 3;
                        self.queue(
                            Hit {
                                motion: Motion::Siphon,
                                ..Hit::new(i, k, amount, true)
                            },
                            2 + n * 4,
                        );
                    }
                }
            }
            64 => {
                let amount = scaled(u.mixed([30, 45, 2500, 0], [0; 4]));
                let (x, y) = center(u.cell);
                let center_cell = u.cell;
                // One clone on each radial lane. Traversal takes one tick per hex.
                for &k in foes {
                    let dist = self.dist(i, k);
                    let (a, b) = center(self.units[k].cell);
                    if dist <= 2
                        && NEIGHBORS[center_cell].iter().any(|&cell| {
                            let (r, s) = center(cell);
                            (a - x, b - y) == ((r - x) * dist, (s - y) * dist)
                        })
                    {
                        self.queue(
                            Hit {
                                motion: Motion::Steal,
                                critical,
                                ..Hit::new(i, k, amount, false)
                            },
                            dist,
                        );
                    }
                }
            }
            65 => {
                let n = if z == 2 { 60 } else { 30 };
                let raw = scaled(u.mixed([23, 35, 150, 0], [3, 5, 16, 0]));
                for b in 0..n {
                    self.queue(
                        Hit {
                            motion: Motion::Feather,
                            critical,
                            ..Hit::new(i, j, raw, false)
                        },
                        1 + b * 8 / n,
                    );
                }
            }
            66 if u.casts % 3 == 0 => {
                let lift = scaled(u.mixed([400, 600, 2500, 0], [0; 4]));
                let split = scaled(u.mixed([180, 270, 2000, 0], [30, 45, 200, 0]));
                self.queue(
                    Hit {
                        stun: 2,
                        critical,
                        ..Hit::new(i, j, lift, false)
                    },
                    1,
                );
                self.queue(
                    Hit {
                        critical,
                        allocate: Allocation::Splash(if z == 2 { 2 } else { 1 }),
                        ..Hit::new(i, j, split, false)
                    },
                    3,
                );
            }
            66 => {
                let raw = scaled(u.mixed([180, 270, 1400, 0], [0; 4]));
                for k in self.through(i, j, foes) {
                    self.queue(
                        Hit {
                            critical,
                            motion: if k == j {
                                Motion::SweepHit
                            } else {
                                Motion::None
                            },
                            ..Hit::new(i, k, raw, false)
                        },
                        1,
                    );
                }
            }
            68 => {
                let pulse = magic([25, 40, 1250][z]);
                let coda = magic([100, 150, 2400][z]);
                let cast_zone = Allocation::Zone(u.cell as u8, 2);
                for n in 0..=4 {
                    let last = n == 4;
                    self.queue(
                        Hit {
                            critical,
                            slow: last,
                            allocate: cast_zone,
                            ..Hit::new(i, j, if last { coda } else { pulse }, true)
                        },
                        1 + 4 * n,
                    );
                }
            }
            72 => {
                let mut slash = magic([550, 835, 9999][z]);
                if self.units[j].stats().role == Role::Tank {
                    slash = mul_div(slash, 3, 2);
                }
                let bomb = magic([560, 875, 9999][z]);
                let t = self.now;
                self.units[i]
                    .study
                    .get_or_insert_with(Default::default)
                    .personal
                    .untargetable = t + 1..t + 5;
                self.queue(
                    Hit {
                        critical,
                        ..Hit::new(i, j, slash, true)
                    },
                    1,
                );
                self.queue(
                    Hit {
                        critical,
                        motion: Motion::Cross,
                        allocate: Allocation::Split(if z == 2 { 8 } else { 2 }),
                        ..Hit::new(i, j, bomb, true)
                    },
                    4,
                );
            }
            _ => unreachable!(),
        }
    }
    pub(super) fn cross_target(&mut self, i: usize, j: usize) {
        let start = self.units[i].cell;
        if self.units[i].hp <= 0 {
            return;
        }
        let target = self.units[j].cell;
        if let Some(cell) = NEIGHBORS[target]
            .iter()
            .copied()
            .filter(|&c| c == start || !self.units.iter().any(|u| u.hp > 0 && u.cell == c))
            .max_by_key(|&c| {
                (
                    radius(start, c),
                    Reverse(if self.side(i) == 0 { c } else { 55 - c }),
                )
            })
        {
            self.units[i].cell = cell;
        }
    }
    pub(super) fn siphon(&mut self, h: Hit) {
        let [u, v] = self.units.get_disjoint_mut([h.src, h.dst]).unwrap();
        if u.hp == 0 || v.hp == 0 || v.recovery > self.now || v.phased(self.now) {
            return;
        }
        let n = h.raw.min((v.max - 1).max(0));
        // The reference says maximum health. This is a transfer of the
        // health ceiling, not a second spell hit through armor and shields.
        v.max -= n;
        v.hp = v.hp.min(v.max);
        u.max += n;
        u.hp += n;
    }
    pub(super) fn disc(&mut self, owner: usize, j: usize, raw: i32) {
        if self.now >= LIMIT {
            return;
        }
        let p = &mut self.units[j]
            .study
            .get_or_insert_with(Default::default)
            .personal;
        p.disc_owner = Some(owner);
        if p.discs.is_empty() {
            p.next_disc = self.now + 4;
        }
        p.discs.push(raw);
        if p.discs.len() < 5 {
            return;
        }
        let burst = mul_div(p.discs.drain(..).sum(), 40, 100);
        p.disc_owner = None;
        let side = self.side(j);
        let mut rest = self.available(side);
        rest.retain(|&k| k != j);
        let mut rest = self.nearest(j, &rest);
        rest.truncate(4);
        let q = &mut self.pending[(self.now + 1) as usize];
        q.push(Hit {
            launch: self.now,
            ..Hit::new(owner, j, burst, true)
        });
        let n = rest.len() as i32;
        for (idx, k) in rest.into_iter().enumerate() {
            let amount = burst / n + i32::from((idx as i32) < burst % n);
            if amount > 0 {
                q.push(Hit {
                    launch: self.now,
                    ..Hit::new(owner, k, amount, true)
                });
            }
        }
    }
    pub(super) fn move_discs(&mut self, side: usize, j: usize) {
        let Some(s) = self.units[j].study.as_mut() else {
            return;
        };
        let Some(owner) = s.personal.disc_owner.take() else {
            return;
        };
        let discs = std::mem::take(&mut s.personal.discs);
        let Some(&next) = self.nearest(j, &self.available(side)).first() else {
            return;
        };
        for n in discs {
            self.disc(owner, next, n);
        }
    }
}
