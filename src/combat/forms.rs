//! Optional form and mark accounting. Contact order, jump destinations, and
//! the flower pattern are testable choices, not frame observations.
use super::{
    hits::{Allocation, Motion},
    Fight, Hit,
};
use crate::{
    grid::{center, ray, DIST, NEIGHBORS},
    unit::{mul_div, Unit},
};

impl Unit {
    pub(crate) fn cougar(&self) -> bool {
        self.key == 80 && self.study.as_ref().is_some_and(|s| s.cougar)
    }

    pub(crate) fn reach(&self) -> i32 {
        if self.study.is_none() {
            return self.stats().reach;
        }
        if self.cougar() {
            1
        } else if self.study.as_ref().is_some_and(|s| {
            (self.key == 73 && s.timers.full_blades)
                || (self.key == 55 && s.personal.violin && self.attacks >= 12)
                || (self.key == 57 && s.personal.rain_end > 0)
        }) {
            i32::MAX
        } else {
            self.stats().reach + i32::from(self.mace()) + self.artifact().map_or(0, |a| a.range)
        }
    }

    fn magic_packet(&self, base: i32, crit: bool) -> i32 {
        let raw = mul_div(base, self.power, 100);
        if crit {
            mul_div(raw, self.crit_percent(), 100)
        } else {
            raw
        }
    }

    pub(super) fn marked_damage(&self, target: usize, raw: i32) -> i32 {
        let Some(counts) = self.study.as_ref().and_then(|s| s.nails.as_ref()) else {
            return raw;
        };
        mul_div(raw, 100 + 15 * i32::from(counts[target]), 100)
    }
}

impl Fight {
    pub(super) fn nails(&mut self, i: usize, j: usize, foes: &[usize], crit: bool) {
        let u = &self.units[i];
        let delay = u.stats().delay;
        let raw = u.magic_packet([15, 22, 400][u.tier], crit);
        let finish = u.magic_packet([125, 185, 2500][u.tier], crit);
        let mut path = foes
            .iter()
            .copied()
            .filter_map(|k| {
                let target = &self.units[k];
                ray(u.cell, self.units[j].cell, target.cell).map(|d| (d, target.tie, k))
            })
            .collect::<Vec<_>>();
        path.sort_unstable();
        for _ in 0..3 {
            for &(_, _, k) in &path {
                self.queue(
                    Hit {
                        motion: Motion::Nail,
                        ..Hit::new(i, k, raw, true)
                    },
                    delay,
                );
            }
        }
        self.queue(
            Hit {
                motion: Motion::Teleport,
                tracking: true,
                ..Hit::new(i, j, finish, true)
            },
            delay + 1,
        );
    }

    pub(super) fn dance(&mut self, i: usize, j: usize, foes: &[usize], crit: bool) {
        let u = &mut self.units[i];
        let z = u.tier;
        let delay = u.stats().delay;
        let cougar = u.hp * 4 > u.max * 3;
        u.study.get_or_insert_with(Default::default).cougar = cougar;
        if cougar {
            let count = [4, 4, 99][z];
            let initial = u.magic_packet([150, 225, 2000][z], crit);
            let gain = [40, 40, 75][z];
            let window = (u.stats().action_lock - delay).max(1);
            let mut order = foes.to_vec();
            order.sort_by_key(|&k| (self.dist(j, k), self.units[k].tie));
            for n in 0..count {
                let target = order[n as usize % order.len()];
                // Linear increase per pounce. Retarget missing recipients at
                // contact, so the 99-pounce cast does not lose its whole budget.
                let raw = mul_div(initial, 100 + n * gain, 100);
                let when = delay + n * window / (count - 1);
                self.queue(
                    Hit {
                        motion: Motion::Pounce,
                        tracking: true,
                        ..Hit::new(i, target, raw, true)
                    },
                    when,
                );
            }
        } else {
            u.heal(u.magic_packet([350, 525, 2000][z], false), self.now);
            let spear = u.magic_packet([360, 540, 3000][z], crit);
            let petals = u.magic_packet([80, 120, 500][z], crit);
            self.queue(Hit::new(i, j, spear, true), delay);
            // Choose three surrounding hexes in a consistent local rotation.
            // The centers are fixed at launch. Occupants are read on impact.
            let target = self.units[j].cell;
            let (x, y) = center(target);
            let sign = if i < self.split { 1 } else { -1 };
            let mut ring = NEIGHBORS[target].clone();
            ring.sort_by_key(|&cell| {
                let (a, b) = center(cell);
                match ((a - x) * sign, (b - y) * sign) {
                    (2, 0) => 0,
                    (1, 1) => 1,
                    (-1, 1) => 2,
                    (-2, 0) => 3,
                    (-1, -1) => 4,
                    _ => 5,
                }
            });
            for n in 0..3 {
                let cell = ring[n * ring.len() / 3];
                self.queue(
                    Hit {
                        allocate: Allocation::Flower(cell as u8),
                        ..Hit::new(i, j, petals, true)
                    },
                    delay + 1,
                );
            }
        }
    }

    /// Impacts occur after the move phase. A jump can never displace an
    /// existing occupant. The mirrored local cell breaks exact ties.
    pub(super) fn landing(&self, i: usize, j: usize) -> Option<usize> {
        let from = self.units[i].cell;
        let goal = self.units[j].cell;
        NEIGHBORS[goal]
            .iter()
            .copied()
            .filter(|&p| p == from || !self.units.iter().any(|u| u.hp > 0 && u.cell == p))
            .min_by_key(|&p| (DIST[p][from], if self.side(i) == 0 { p } else { 55 - p }))
    }
    pub(super) fn land(&mut self, i: usize, j: usize) {
        if let Some(p) = self.landing(i, j) {
            self.units[i].cell = p;
            self.units[i].target = Some(j);
        }
    }

    pub(super) fn jump_back(&mut self, i: usize) {
        self.units[i].study.as_mut().unwrap().cougar = false;
        let goal = if self.flip {
            55 - self.slot[i]
        } else {
            self.slot[i]
        };
        let from = self.units[i].cell;
        let best = (0usize..56)
            .filter(|&p| p == from || !self.units.iter().any(|u| u.hp > 0 && u.cell == p))
            .min_by_key(|&p| {
                (
                    DIST[p][goal],
                    DIST[p][from],
                    if self.side(i) == 0 { p } else { 55 - p },
                )
            });
        self.units[i].cell = best.unwrap_or(from);
    }
}
