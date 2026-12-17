//! The first projectile, follow-ups and a reduced Encore projectile are
//! separate contacts. Distinct arrivals matter for shields and mana caps.
use super::{
    hits::{Allocation, Motion},
    *,
};
use crate::study::calibrated::Amount;
use crate::{grid::center, unit::mul_div};
use std::cmp::Reverse;

impl Fight {
    pub(super) fn strafe(&mut self, i: usize, j: usize) {
        let u = &self.units[i];
        if u.hp <= 0 {
            return;
        }
        let p = u.cell;
        let target = self.units[j].cell;
        let pick = (p / 7 * 7..p / 7 * 7 + 7)
            .filter(|&c| {
                c != p
                    && DIST[p][c] <= 4
                    && radius(c, target) < 100
                    && !self.units.iter().any(|v| v.hp > 0 && v.cell == c)
            })
            .min_by_key(|&c| {
                (
                    Reverse(DIST[p][c]),
                    radius(c, target),
                    if self.side(i) == 0 { c } else { 55 - c },
                )
            });
        if let Some(to) = pick {
            self.units[i].cell = to;
        }
    }
    pub(super) fn volley(&mut self, i: usize, j: usize, power: i32, critical: bool) {
        let u = &self.units[i];
        let key = u.key;
        let magic = key != 23;
        let (n, delay) = match key {
            7 => (3, 2),
            23 => (2, 3),
            84 => (3, 2),
            _ => unreachable!(),
        };
        let single = match key {
            7 => Amount::points(u.ranked([70, 105, 155, 275])).ratio(u.power, 100),
            23 => u.mixed_amount([90, 135, 205, 350], [8, 12, 18, 31]),
            _ => Amount::points(power).ratio(1, 3),
        };
        let per = if critical && key != 84 {
            single.ratio(u.crit_percent(), 100)
        } else {
            single
        };
        let encore = u.encore;
        if key == 23 {
            // Only change cells after path reservations have been applied.
            self.queue(
                Hit {
                    motion: Motion::Strafe,
                    ..Hit::new(i, j, 0, false)
                },
                0,
            );
        }
        for step in 0..n + i32::from(encore > 0) {
            let amount = if step < n {
                per
            } else {
                per.ratio(encore, 100)
            };
            self.queue(
                Hit {
                    tracking: true,
                    critical,
                    remainder: amount.fraction(),
                    ..Hit::new(i, j, amount.whole(), magic)
                },
                // The two follow-ups can arrive within one simulation tick.
                delay + if key == 23 { (step + 1) / 2 } else { step },
            );
        }
    }
    // Sweep repositions only after ordinary movement. The damage ray was
    // fixed at cast time. Prefer an open flank on our side of the target.
    pub(super) fn sweep(&mut self, i: usize, j: usize) {
        let from = self.units[i].cell;
        let to = self.units[j].cell;
        let normal = |c| if self.side(i) == 0 { c } else { 55 - c };
        let (x, y) = center(normal(from));
        let (a, b) = center(normal(to));
        let pick = crate::grid::NEIGHBORS[to]
            .iter()
            .copied()
            .filter(|&p| {
                DIST[p][from] <= 2
                    && (p == from || !self.units.iter().any(|u| u.hp > 0 && u.cell == p))
            })
            .min_by_key(|&p| {
                let (c, d) = center(normal(p));
                let cross = (x - a) * (d - b) - (y - b) * (c - a);
                (
                    d < b,
                    cross <= 0,
                    Reverse(d),
                    Reverse(radius(p, from)),
                    normal(p),
                )
            });
        if let Some(p) = pick {
            self.units[i].cell = p;
        }
    }
    pub(super) fn dive(&mut self, i: usize, j: usize, power: i32, critical: bool) {
        self.units[i]
            .study
            .get_or_insert_with(Default::default)
            .timers
            .leap = Some((self.now, self.now + 2));
        self.queue(
            Hit {
                critical,
                allocate: Allocation::Dive,
                ..Hit::new(i, j, power, false)
            },
            2,
        );
    }
    pub(super) fn dive_impact(&mut self, h: Hit) -> Vec<Hit> {
        let i = h.src;
        if self.units[i].hp == 0 {
            return vec![];
        }
        let foes = self.available(1 - self.side(i));
        let j = if foes.contains(&h.dst) {
            h.dst
        } else {
            let Some(&k) = self.nearest(i, &foes).first() else {
                return vec![];
            };
            k
        };
        // Prefer a free flank beyond the target's rank. In a packed
        // formation the attacker may have to stop on the near side.
        let from = self.units[i].cell;
        let to = self.units[j].cell;
        let reverse = to / 7 > from / 7 || (to / 7 == from / 7 && self.side(i) == 1);
        let normal = |c: usize| if reverse { 55 - c } else { c };
        if let Some(cell) = crate::grid::NEIGHBORS[to]
            .iter()
            .copied()
            .filter(|&p| p == from || !self.units.iter().any(|v| v.hp > 0 && v.cell == p))
            .min_by_key(|&p| {
                (
                    (normal(p) / 7).cmp(&(normal(to) / 7)),
                    radius(from, p),
                    normal(p),
                )
            })
        {
            self.units[i].cell = cell;
            self.units[i].target = Some(j);
        }
        foes.into_iter()
            .filter(|&k| self.dist(j, k) <= 1)
            .map(|k| Hit {
                dst: k,
                allocate: Allocation::Single,
                ..h
            })
            .collect()
    }
    pub(super) fn surf(&mut self, i: usize, j: usize, foes: &[usize], critical: bool) {
        let u = &self.units[i];
        let z = u.tier;
        let (x, y) = center(u.cell);
        let (a, b) = center(self.units[j].cell);
        let (dx, dy) = (a - x, b - y);
        let mut line = foes
            .iter()
            .copied()
            .filter_map(|k| {
                let (c, d) = center(self.units[k].cell);
                let (rx, ry) = (c - x, d - y);
                let along = rx * dx + 3 * ry * dy;
                (along > 0 && 3 * (ry * dx - rx * dy).pow(2) <= radius(u.cell, self.units[j].cell))
                    .then_some((along, self.units[k].tie, k))
            })
            .collect::<Vec<_>>();
        line.sort_unstable();
        let ap = u.power;
        let crit = u.crit_percent();
        let last = line.last().map(|r| r.2);
        for (n, (_, _, k)) in line.into_iter().enumerate() {
            let amount = ([160, 240, 2000][z] * ap + [3, 4, 50][z] * self.units[k].max) / 100;
            self.queue(
                Hit {
                    stun: 2,
                    critical,
                    motion: if Some(k) == last {
                        Motion::Teleport
                    } else {
                        Motion::None
                    },
                    ..Hit::new(
                        i,
                        k,
                        if critical {
                            mul_div(amount, crit, 100)
                        } else {
                            amount
                        },
                        true,
                    )
                },
                2 + n as i32,
            );
        }
    }
}
