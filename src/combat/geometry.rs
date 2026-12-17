//! Spatial and repeated spell impacts for the calibrated model. Deductions
//! about lane width, travel and simultaneous ties are kept local to this model.
use super::{hits::Allocation, *};
use crate::{grid::center, unit::mul_div};

/// Sixteen evenly spaced rays form eight axes. Centers lie on a staggered
/// lattice with vertical pitch sqrt(3)/2. Use a half-hex tube and admit a
/// recipient only once per wave where two adjacent rays overlap.
pub(super) fn in_fan(origin: usize, cell: usize) -> bool {
    if origin == cell {
        return false;
    }
    const AXES: [(i64, i64); 8] = [
        (1000, 0),
        (924, 383),
        (707, 707),
        (383, 924),
        (0, 1000),
        (-383, 924),
        (-707, 707),
        (-924, 383),
    ];
    let (x, y) = center(origin);
    let (u, v) = center(cell);
    let (dx, dy) = (i64::from(u - x) * 1000, i64::from(v - y) * 1732);
    AXES.iter()
        .any(|&(a, b)| (a * dy - b * dx).pow(2) <= (a * a + b * b) * 1_000_000)
}

fn project(start: usize, end: usize, cell: usize) -> Option<i32> {
    let (x, y) = center(start);
    let (u, v) = center(end);
    let (a, b) = center(cell);
    let (dx, dy, cx, cy) = (u - x, v - y, a - x, b - y);
    let parallel = dx * cx + 3 * dy * cy;
    (parallel > 0 && 3 * (dx * cy - dy * cx).pow(2) <= dx * dx + 3 * dy * dy).then_some(parallel)
}

impl Fight {
    pub(super) fn through(&self, i: usize, j: usize, foes: &[usize]) -> Vec<usize> {
        let start = self.units[i].cell;
        let end = self.units[j].cell;
        let mut line = foes
            .iter()
            .filter_map(|&k| {
                project(start, end, self.units[k].cell).map(|d| (d, self.units[k].tie, k))
            })
            .collect::<Vec<_>>();
        line.sort_unstable();
        line.into_iter().map(|(_, _, k)| k).collect()
    }
    pub(super) fn shockwave_axis(&self, i: usize, foes: &[usize]) -> Option<usize> {
        foes.iter().copied().max_by_key(|&j| {
            let line = self.through(i, j, foes);
            (
                line.len(),
                line.iter()
                    .map(|&k| i64::from(self.units[k].hp))
                    .sum::<i64>(),
                self.units[j].tie,
            )
        })
    }
    pub(super) fn line_spell(
        &mut self,
        i: usize,
        j: usize,
        foes: &[usize],
        power: i32,
        critical: bool,
    ) {
        let u = &self.units[i];
        let (delay, key, z) = (u.stats().delay, u.key, u.tier);
        let mut line = self.through(i, j, foes);
        if key == 52 {
            line.sort_by_key(|&k| std::cmp::Reverse((self.units[k].hp, self.units[k].tie)));
        }
        let small = if key == 52 {
            let v = mul_div([95, 145, 1500][z], u.power, 100);
            if critical {
                mul_div(v, u.crit_percent(), 100)
            } else {
                v
            }
        } else {
            0
        };
        let mut remaining = 10000;
        for (pos, k) in line.into_iter().enumerate() {
            let amount = match key {
                34 => mul_div(power, remaining, 10000),
                52 if pos >= 2 => small,
                _ => power,
            };
            if key == 34 {
                remaining = (remaining * 70 / 100).max(2500);
            }
            self.queue(
                Hit {
                    critical,
                    weaken: key == 53,
                    ..Hit::new(i, k, amount, key != 53)
                },
                delay,
            );
        }
    }
    pub(super) fn foxfire(&mut self, i: usize, j: usize, foes: &[usize], critical: bool) {
        let u = &self.units[i];
        let z = u.tier;
        let count = (6 + (u.casts - 1) * if z == 2 { 4 } else { 2 }).min(14);
        let magic = |v| {
            let base = mul_div(v, u.power, 100);
            if critical {
                mul_div(base, u.crit_percent(), 100)
            } else {
                base
            }
        };
        let orb = magic([27, 40, 400][z]);
        let heart = magic([235, 350, 2000][z]);
        let mut targets = vec![j];
        if count == 14 {
            let mut near = self.nearest(j, foes);
            near.retain(|&k| k != j && self.dist(k, j) <= 2);
            targets.extend(near);
            self.queue(
                Hit {
                    critical,
                    ..Hit::new(i, j, heart, true)
                },
                2,
            );
        }
        for n in 0..count {
            let dst = targets[n as usize % targets.len()];
            self.queue(
                Hit {
                    critical,
                    tracking: true,
                    ..Hit::new(i, dst, orb, true)
                },
                2 + n * 2 / count,
            );
        }
    }
    pub(super) fn record(&mut self, i: usize, j: usize, critical: bool) {
        let u = &self.units[i];
        let scale = |v| {
            if critical {
                mul_div(v, u.crit_percent(), 100)
            } else {
                v
            }
        };
        let direct = scale(u.mixed([155, 235, 370, 0], [0; 4]));
        let second = scale(u.mixed([125, 190, 300, 0], [15, 25, 35, 0]));
        self.queue(
            Hit {
                critical,
                tracking: true,
                allocate: Allocation::Vortex(second * 3),
                ..Hit::new(i, j, direct, false)
            },
            4,
        );
    }
    pub(super) fn start_record(&mut self, mut h: Hit, pool: i32) -> Vec<Hit> {
        let foes = self.available(self.side(h.dst));
        if !foes.contains(&h.dst) {
            let Some(&first) = self.nearest(h.src, &foes).first() else {
                return vec![];
            };
            h.dst = first;
        }
        let center = self.units[h.dst].cell;
        let mut now = vec![Hit {
            allocate: Allocation::Single,
            ..h
        }];
        for n in 0..6 {
            let packet = Hit {
                raw: pool * (n + 1) / 6 - pool * n / 6,
                allocate: Allocation::Fixed(center as u8),
                tracking: false,
                ..h
            };
            if n == 0 {
                now.extend(self.allocate_at_contact(packet));
            } else if let Some(q) = self.pending.get_mut((self.now + 2 * n) as usize) {
                q.push(packet);
            }
        }
        now
    }
    pub(super) fn split_beam(&mut self, i: usize, j: usize, critical: bool) {
        use crate::study::calibrated::Amount;
        let u = &self.units[i];
        let scale = |v| {
            let raw = Amount::points(v).ratio(u.power, 100);
            if critical {
                raw.ratio(u.crit_percent(), 100)
            } else {
                raw
            }
        };
        let direct = scale([275, 415, 660][u.tier]);
        let splash = scale([36, 54, 86][u.tier]);
        // The observed channel has an initial contact plus eight updates
        // over two seconds. The four expanding rings span that same interval.
        // Each wave acquires a single live center at impact, even on a kill.
        for n in 0..9 {
            let part = direct.share(n, 9);
            let burst = if matches!(n, 0 | 3 | 5 | 8) {
                splash
            } else {
                Amount::points(0)
            };
            self.queue(
                Hit {
                    allocate: Allocation::Channel(burst.whole(), burst.fraction() as u16),
                    critical,
                    remainder: part.fraction(),
                    ..Hit::new(i, j, part.whole(), true)
                },
                1 + n,
            );
        }
    }
    pub(super) fn rapid_packets(&mut self, i: usize, foes: &[usize], critical: bool) {
        let u = &self.units[i];
        let z = u.tier;
        let (count, raw, ticks) = match u.key {
            56 => (
                16 + u.bonus_speed_pct(self.now) / 35,
                u.mixed([43, 65, 350, 0], [6, 9, 30, 0]),
                8,
            ),
            58 => ([7, 7, 25][z], mul_div([50, 75, 1500][z], u.power, 100), 12),
            60 => ([30, 30, 60][z], mul_div([19, 29, 200][z], u.power, 100), 8),
            _ => unreachable!(),
        };
        let (key, delay) = (u.key, u.stats().delay);
        let amount = if critical {
            mul_div(raw, u.crit_percent(), 100)
        } else {
            raw
        };
        let mut near = self.nearest(i, foes);
        near.truncate(3);
        if near.is_empty() {
            return;
        }
        for n in 0..count {
            let target = near[n as usize % near.len()];
            self.queue(
                Hit {
                    tracking: true,
                    critical,
                    ..Hit::new(i, target, amount, key != 56)
                },
                delay + n * ticks / count,
            );
        }
    }
}
