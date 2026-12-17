//! Numerical packet schedules for the calibrated study. Skill shapes and
//! inter-packet spacing are separate hypotheses from the printed amounts.
use super::{Fight, Hit};
use crate::{study::calibrated::Amount, unit::mul_div};

impl Fight {
    /// The six contacts follow the live target. Alternating two shots per
    /// lateral dash is a spacing hypothesis, independent of packet damage.
    pub(super) fn lasers(&mut self, i: usize, j: usize, power: i32, critical: bool) {
        let delay = self.units[i].stats().delay;
        for n in 0..6 {
            self.queue(
                Hit {
                    critical,
                    motion: if n % 2 == 0 {
                        super::hits::Motion::LaserDash
                    } else {
                        super::hits::Motion::None
                    },
                    allocate: super::hits::Allocation::Laser,
                    ..Hit::new(i, j, power, false)
                },
                delay + n,
            );
        }
    }

    pub(super) fn channels(
        &mut self,
        i: usize,
        j: usize,
        foes: &[usize],
        budget: Amount,
        critical: bool,
    ) {
        let u = &self.units[i];
        let (key, p) = (u.key, u.power);
        let accent = |base| {
            Amount::points(u.ranked(base))
                .ratio(p, 100)
                .ratio(if critical { u.crit_percent() } else { 100 }, 100)
        };
        let note = accent([20, 30, 45, 75]);
        let high = accent([45, 68, 100, 170]);
        // Preserve the whole budget. Floor cumulative amounts, not each hit.
        for n in 0..10 {
            let amount = budget.share(n, 10);
            let delay = if key == 30 { n * 4 / 10 } else { n + 1 };
            self.queue(
                Hit {
                    critical,
                    remainder: amount.fraction(),
                    ..Hit::new(i, j, amount.whole(), key == 31)
                },
                delay,
            );
        }
        if key != 31 {
            return;
        }
        let stars = self.sides[self.side(i)]
            .iter()
            .filter(|&&k| self.units[k].tier >= 2)
            .fold(0u128, |mask, &k| mask | (1 << self.units[k].key))
            .count_ones();
        let stars = self.teams[self.side(i)]
            .special
            .fan_stars
            .map_or(stars, u32::from);
        if stars >= 1 {
            let targets = self.nearest(i, foes);
            for n in 0..6 {
                let target = targets[n as usize % targets.len()];
                self.queue(
                    Hit {
                        critical,
                        remainder: note.fraction(),
                        ..Hit::new(i, target, note.whole(), true)
                    },
                    1 + n * 10 / 6,
                );
            }
        }
        if stars >= 4 {
            for &k in foes {
                self.queue(
                    Hit {
                        critical,
                        remainder: high.fraction(),
                        ..Hit::new(i, k, high.whole(), true)
                    },
                    0,
                );
            }
        }
    }

    pub(super) fn fists(&mut self, i: usize, j: usize, foes: &[usize], power: i32) {
        let u = &self.units[i];
        let (z, p) = (u.tier, u.power);
        let count = [5, 5, 40][z];
        let edm = u.traits().edm;
        let area = mul_div(power, [35 * 5, 55 * 5, 500 * 40][z], u.stats().power[z]);
        let mut friends = self.available(self.side(i));
        friends.retain(|&k| k != i);
        friends.sort_by_key(|&k| (self.dist(i, k), self.units[k].tie));
        for k in friends.into_iter().take([2, 2, 10][z]) {
            self.units[k].protect_for([125, 165, 215][z] * p / 100, self.now, 8);
        }
        for &k in foes {
            if self.dist(j, k) > 2 {
                continue;
            }
            let total = if k == j { power } else { area };
            for n in 0..count {
                let raw = mul_div(total, n + 1, count) - mul_div(total, n, count);
                self.queue(
                    Hit {
                        lifesteal: 15 * i32::from(edm),
                        ..Hit::new(i, k, raw, false)
                    },
                    1 + 7 * n / count,
                );
                if edm && n == count - 1 {
                    self.queue(
                        Hit {
                            lifesteal: 15,
                            ..Hit::new(i, k, raw, false)
                        },
                        8,
                    );
                }
            }
        }
    }

    pub(super) fn beats(&mut self, i: usize, j: usize, foes: &[usize], power: i32) {
        let u = &self.units[i];
        let z = u.tier;
        let spent = u.study.as_ref().unwrap().timers.beats;
        let each = [200, 300, 2600][z] + spent * [10, 15, 350][z];
        let amount = mul_div(power, each, [225, 350, 6600][z]);
        for &k in foes {
            if self.dist(i, k) <= 2 {
                self.queue(Hit::new(i, k, power, false), 1);
            }
        }
        for tick in 2..=5 {
            self.queue(Hit::new(i, j, amount, false), tick);
        }
    }

    pub(super) fn lasting_effects(&mut self, i: usize) {
        let now = self.now;
        if let Some((source, damage)) = self.units[i].growth_tick(now) {
            for k in self.available(1 - self.side(i)) {
                if self.dist(i, k) <= 1 {
                    self.queue(Hit::new(source, k, damage, true), 0);
                }
            }
        }
        if self.units[i].key == 74 {
            self.units[i].boost_mundo();
            if let Some(r) = self.units[i].recovery_tick(now) {
                for k in self.available(1 - self.side(i)) {
                    if self.dist(i, k) <= r.radius {
                        self.queue(Hit::new(i, k, r.damage, true), 0);
                    }
                }
            }
        }
    }
}
