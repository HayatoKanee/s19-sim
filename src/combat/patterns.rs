//! Geometry, delayed fields and independent hit budgets for the study.
use super::{hits::Allocation, *};
use crate::{grid::center, unit::mul_div};

impl Fight {
    pub(super) fn cone(&self, i: usize, j: usize, foes: &[usize], reach: i32) -> Vec<usize> {
        let (x, y) = center(self.units[i].cell);
        let (a, b) = center(self.units[j].cell);
        let len = radius(self.units[i].cell, self.units[j].cell);
        std::iter::once(j)
            .chain(foes.iter().copied().filter(|&k| {
                if k == j || self.dist(i, k) > reach {
                    return false;
                }
                let (c, d) = center(self.units[k].cell);
                let dot = (a - x) * (c - x) + 3 * (b - y) * (d - y);
                dot > 0 && 4 * dot * dot >= len * radius(self.units[i].cell, self.units[k].cell)
            }))
            .collect()
    }

    pub(super) fn sand_field(&mut self, i: usize, j: usize, power: i32, critical: bool) {
        // Distribute the archived five-second budget over half-second
        // contacts. Keep the remainder for the next pulse on odd budgets.
        for pulse in 1..=10 {
            self.queue(
                Hit {
                    allocate: Allocation::Aura(2),
                    critical,
                    ..Hit::new(
                        i,
                        j,
                        mul_div(power, pulse, 10) - mul_div(power, pulse - 1, 10),
                        true,
                    )
                },
                2 * pulse,
            );
        }
    }

    pub(super) fn poison_notes(
        &mut self,
        i: usize,
        j: usize,
        foes: &[usize],
        power: i32,
        critical: bool,
    ) {
        let mut pool: Vec<_> = foes.iter().copied().filter(|&k| k != j).collect();
        pool.sort_unstable_by_key(|&k| {
            let v = &self.units[k];
            (
                v.study
                    .as_ref()
                    .is_some_and(|s| s.timers.poison_until > self.now),
                radius(v.cell, self.units[j].cell),
                v.tie,
                self.slot[k],
            )
        });
        // The primary receives two stacks. Each of the next two targets
        // receives a single stack. Later casts add independent timelines.
        for k in std::iter::once(j).chain(pool.into_iter().take(2)) {
            let total = if k == j { power } else { power / 2 };
            self.units[k]
                .study
                .get_or_insert_with(Default::default)
                .timers
                .poison_until = self.now + 61;
            for n in 0..15 {
                let amount = mul_div(total, n + 1, 15) - mul_div(total, n, 15);
                self.queue(
                    Hit {
                        critical,
                        ..Hit::new(i, k, amount, true)
                    },
                    1 + n * 4,
                );
            }
        }
    }

    pub(super) fn bombs(&mut self, i: usize, j: usize, foes: &[usize], power: i32, critical: bool) {
        // The finishing detonation retains the primary target even in a duel.
        let mut targets = self.nearest(i, foes);
        targets.retain(|&k| k != j);
        let delay = self.units[i].stats().delay;
        for (step, k) in targets
            .into_iter()
            .take(2)
            .chain(std::iter::once(j))
            .enumerate()
        {
            let amount = if k == j { power } else { power / 2 };
            self.queue(
                Hit {
                    critical,
                    ..Hit::new(i, k, amount, false)
                },
                delay + step as i32,
            );
        }
    }
}

impl Unit {
    pub(super) fn brew(&self, healing: bool) -> i32 {
        let (flat, pct) = if healing {
            (self.ranked([60, 66, 74, 85]), 2)
        } else {
            (self.ranked([60, 80, 100, 170]), 6)
        };
        let base = mul_div(flat, self.power, 100) + mul_div(self.max, pct, 100);
        let stars = self.study.as_ref().map_or(0, |s| s.timers.star_allies);
        mul_div(base, 100 + 12 * stars, 100)
    }
}
