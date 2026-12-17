//! Resolve the two endpoints of the longest uncovered lane, including
//! empty cells between them. Painted units keep the mark when they move.
use super::{hits::Motion, *};
use std::cmp::Reverse;

impl Fight {
    pub(super) fn painted(&self, side: usize, k: usize) -> bool {
        self.units[k]
            .study
            .as_ref()
            .is_some_and(|s| s.personal.painted)
            || self.teams[side].paint & (1 << self.units[k].cell) != 0
    }
    pub(super) fn paint_lane(&self, i: usize, foes: &[usize]) -> (u64, usize) {
        let side = self.side(i);
        let mut free = foes
            .iter()
            .copied()
            .filter(|&j| !self.painted(side, j))
            .collect::<Vec<_>>();
        if free.is_empty() {
            free = foes.to_vec();
        }
        let mut best = None;
        for &a in &free {
            for &b in &free {
                let from = self.units[a].cell;
                let to = self.units[b].cell;
                let cells = (0..56)
                    .filter(|&k| k == from || ray(from, to, k).is_some())
                    .fold(0u64, |m, k| m | (1 << k));
                let n = free
                    .iter()
                    .filter(|&&k| cells & (1 << self.units[k].cell) != 0)
                    .count();
                let rank = (
                    n,
                    radius(from, to),
                    Reverse(radius(self.units[i].cell, from)),
                    self.units[b].tie,
                    self.units[a].tie,
                );
                if best.is_none_or(|(score, _, _)| rank > score) {
                    best = Some((rank, cells, b));
                }
            }
        }
        best.map(|(_, cells, j)| (cells, j)).unwrap_or((0, i))
    }
    pub(super) fn skate(&mut self, i: usize, foes: &[usize], critical: bool) {
        let (paint, end) = self.paint_lane(i, foes);
        let u = &self.units[i];
        let ad = u.mixed([70, 105, 5000, 0], [10, 15, 999, 0]);
        let raw = if critical {
            crate::unit::mul_div(ad, u.crit_percent(), 100)
        } else {
            ad
        };
        let pop = u.casts % 3 == 0;
        let side = self.side(i);
        self.teams[side].paint |= paint;
        for &j in foes {
            if paint & (1 << self.units[j].cell) != 0 {
                self.units[j]
                    .study
                    .get_or_insert_with(Default::default)
                    .personal
                    .painted = true;
                self.queue(
                    Hit {
                        critical,
                        motion: if j == end {
                            Motion::Teleport
                        } else {
                            Motion::None
                        },
                        ..Hit::new(i, j, raw, false)
                    },
                    1,
                );
            }
            if pop && self.painted(side, j) {
                self.queue(
                    Hit {
                        critical,
                        ..Hit::new(i, j, crate::unit::mul_div(raw, 325, 100), false)
                    },
                    2,
                );
            }
        }
        if pop {
            self.teams[side].wipe_at = self.now + 3;
        }
    }
    pub(super) fn clear_paint(&mut self, side: usize) {
        self.teams[side].paint = 0;
        self.teams[side].wipe_at = 0;
        for &j in &self.sides[1 - side] {
            if let Some(s) = &mut self.units[j].study {
                s.personal.painted = false;
            }
        }
    }
}
