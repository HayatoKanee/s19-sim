//! Local estimates for the approach to the first attack. Every claim references
//! the same occupied board. Only an accepted allied move can open a new lane.
//! Keep the seeded lottery for equally plausible opposing arrivals.
use super::approach::walk;
use super::*;
use crate::grid::{center, NEIGHBORS};

type Claim = (usize, usize); // destination, actor
const FRONT: std::ops::Range<usize> = 21..35;
const APPROACH: i32 = 8;

impl Fight {
    fn priority(&self, i: usize) -> (usize, bool, i32, i32, usize) {
        let u = &self.units[i];
        let local = if self.side(i) == 0 {
            u.cell
        } else {
            55 - u.cell
        };
        // After departure, preserve the vanguard's access to the next hex.
        let trailing = self.now > 1 && u.stats().role != Role::Tank;
        // Of two equally near melee units, prefer a straight line over a bend.
        let span = u.target.map_or(0, |j| radius(u.cell, self.units[j].cell));
        (local / 7, trailing, -span, -u.stats().speed, self.slot[i])
    }

    fn opening_step(&self, i: usize, proposed: usize, occupied: u64) -> usize {
        let u = &self.units[i];
        let Some(j) = u.target else { return proposed };
        if u.reach() != 1 {
            return proposed;
        }
        let v = &self.units[j];
        let from = u.cell;
        let goal = v.cell;
        let distance = DIST[from][goal];
        let empty = |p: usize| occupied & (1 << p) == 0;
        if FRONT.contains(&from) {
            // Two frontliners can approach through either common hex. Make
            // one contest instead of allowing the two to slide past each other.
            if distance == 2 && v.target == Some(i) && v.reach() == 1 && FRONT.contains(&goal) {
                let faster = if (u.stats().speed, self.slot[i]) > (v.stats().speed, self.slot[j]) {
                    from
                } else {
                    goal
                };
                return NEIGHBORS[from]
                    .iter()
                    .copied()
                    .find(|&p| empty(p) && p / 7 != faster / 7 && DIST[p][goal] == 1)
                    .unwrap_or(proposed);
            }
            // A mutually focused pair two rows apart contests one landing.
            // Agree on the rear unit's lane before resolving initiative.
            if distance == 2 && v.target == Some(i) && v.reach() == 1 && !FRONT.contains(&goal) {
                return NEIGHBORS[from]
                    .iter()
                    .copied()
                    .filter(|&p| empty(p) && DIST[p][goal] == 1)
                    .max_by_key(|&p| if self.side(j) == 0 { p } else { 55 - p })
                    .unwrap_or(proposed);
            }
            if distance >= 4 {
                // A long, symmetric approach favors the inner lane.
                let score = |x: usize| (DIST[x][goal], radius(x, goal));
                return NEIGHBORS[from]
                    .iter()
                    .copied()
                    .filter(|&n| empty(n) && score(n) == score(proposed))
                    .min_by_key(|&n| ((center(n).0 * 2 - 13).abs(), n != proposed))
                    .unwrap_or(proposed);
            }
        } else if distance == 3 && u.stats().role == Role::Tank {
            // A second melee unit in the same row needs a parallel lane.
            let friends = &self.sides[self.side(i)];
            if friends.iter().any(|&k| {
                k != i
                    && self.units[k].hp > 0
                    && self.units[k].cell / 7 == from / 7
                    && self.units[k].reach() == 1
            }) {
                return NEIGHBORS[from]
                    .iter()
                    .copied()
                    .filter(|&p| {
                        empty(p)
                            && DIST[p][goal] == 2
                            && NEIGHBORS[p].iter().any(|&n| empty(n) && DIST[n][goal] == 1)
                    })
                    .min_by_key(|&p| {
                        let crowd = friends
                            .iter()
                            .filter(|&&k| {
                                k != i && self.units[k].hp > 0 && DIST[p][self.units[k].cell] <= 1
                            })
                            .count();
                        (crowd, p != proposed)
                    })
                    .unwrap_or(proposed);
            }
        }
        proposed
    }

    fn keep_heading(&self, i: usize, proposed: usize, occupied: u64) -> usize {
        let u = &self.units[i];
        let prev = usize::from(self.last_cell[i]);
        if prev >= 56 || u.attacks != 0 || u.casts != 0 || u.reach() != 1 {
            return proposed;
        }
        let Some(j) = u.target else { return proposed };
        let goal = self.units[j].cell;
        if self.dist(i, j) != 2 || DIST[proposed][goal] != 1 {
            return proposed;
        }
        let (a, b) = center(prev);
        let (x, y) = center(u.cell);
        NEIGHBORS[u.cell]
            .iter()
            .copied()
            .find(|&p| {
                center(p) == (2 * x - a, 2 * y - b)
                    && occupied & (1 << p) == 0
                    && DIST[p][goal] == 1
            })
            .unwrap_or(proposed)
    }

    fn reroute(&self, i: usize, mask: u64) -> Option<usize> {
        let u = &self.units[i];
        let side = self.side(i);
        let goal = self.units[u.target?].cell;
        let route = walk(u.cell, goal, u.reach(), mask, side == 1, self.model);
        if let Some((_, step)) = route {
            return step;
        }
        if self.now == 1 {
            return None;
        }
        // The last opening beside the target may now be reserved. Choose
        // another reachable enemy from the same occupancy snapshot.
        self.sides[1 - side]
            .iter()
            .copied()
            .filter(|&j| {
                self.units[j].hp > 0
                    && self.units[j].recovery <= self.now
                    && !self.units[j].phased(self.now)
                    && self.may_focus(i, j, false)
            })
            .filter_map(|j| {
                walk(
                    u.cell,
                    self.units[j].cell,
                    u.reach(),
                    mask,
                    side == 1,
                    self.model,
                )
                .map(|(steps, p)| (steps, self.units[j].tie, self.slot[j], p))
            })
            .min()
            .and_then(|v| v.3)
    }

    fn allocate_lanes(&mut self, moves: &mut Vec<Claim>, occupied: u64) {
        moves.sort_unstable_by_key(|&(_, i)| self.priority(i));
        let mut claimed = 0u64;
        let mut free = [0u64; 2];
        let mut waiting = Vec::new();
        moves.retain(|&(p, i)| {
            if claimed & (1 << p) != 0 {
                waiting.push((p, i));
                return false;
            }
            claimed |= 1 << p;
            free[self.side(i)] |= 1 << self.units[i].cell;
            true
        });
        // A faster enemy starting farther back contests a frontliner's
        // arrival. Resolve such races before any vacancy is used.
        for &(p, i) in &waiting {
            let Some((_, k)) = moves.iter_mut().find(|(d, _)| *d == p) else {
                continue;
            };
            if self.side(*k) == self.side(i)
                || self.units[*k].stats().speed >= self.units[i].stats().speed
                || self.priority(*k).0 == self.priority(i).0
            {
                continue;
            }
            let low = self.slot[i] < self.slot[*k];
            if (self.movement.below(2) == 0) == low {
                free[self.side(*k)] &= !(1 << self.units[*k].cell);
                free[self.side(i)] |= 1 << self.units[i].cell;
                *k = i;
            }
        }
        for (p, i) in waiting {
            let side = self.side(i);
            if !moves
                .iter()
                .any(|&(v, k)| v == p && k != i && self.side(k) == side)
            {
                continue;
            }
            let mask = (occupied & !free[side]) | claimed;
            if let Some(n) = self.reroute(i, mask) {
                moves.push((n, i));
                claimed |= 1 << n;
            }
        }
    }

    pub(super) fn resolve_moves(&mut self, moves: &mut Vec<Claim>, occupied: u64) {
        if moves.is_empty() {
            return;
        }
        let opening = self.model == Model::Calibrated && self.now <= APPROACH;
        if opening {
            if self.now == 1 {
                self.intercept(moves, occupied);
            }
            let mut claimed = 0u64;
            let mut race = false;
            for (p, i) in moves.iter_mut() {
                *p = if self.now == 1 {
                    self.opening_step(*i, *p, occupied)
                } else {
                    self.keep_heading(*i, *p, occupied)
                };
                race |= claimed & (1 << *p) != 0;
                claimed |= 1 << *p;
            }
            if race {
                self.allocate_lanes(moves, occupied);
            }
            if self.now == 1 {
                self.follow(moves, occupied);
            }
        } else {
            self.draw_moves(moves);
        }
        for &(p, i) in moves.iter() {
            if opening {
                self.last_cell[i] = self.units[i].cell as u8;
            }
            self.units[i].cell = p;
            self.units[i].action = "move";
        }
    }
    fn draw_moves(&mut self, moves: &mut Vec<Claim>) {
        moves.sort_unstable_by_key(|&(p, i)| (if self.flip { 55 - p } else { p }, self.slot[i]));
        let mut first = 0;
        let mut count = 0;
        while first < moves.len() {
            let mut end = first + 1;
            while end < moves.len() && moves[end].0 == moves[first].0 {
                end += 1;
            }
            let chosen = if end - first > 1 {
                first + self.movement.below(end - first)
            } else {
                first
            };
            moves[count] = moves[chosen];
            count += 1;
            first = end;
        }
        moves.truncate(count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::DIST;
    fn lanes(left: &[(usize, i32)], right: &[(usize, i32)], seed: u32) -> Fight {
        let pieces = |source: &[(usize, i32)]| {
            source
                .iter()
                .map(|&(k, p)| Piece(k, 1, p, vec![]))
                .collect::<Vec<_>>()
        };
        let a = pieces(left);
        let b = pieces(right);
        let battle = Battle {
            left: &a,
            right: &b,
            stage: 2,
            perks: [&[], &[]],
            scale: 100,
            loss: 2,
        };
        Fight::new(
            &battle,
            &mut Random::seed(&[seed]),
            Model::Calibrated,
            StudyInputs::default(),
            None,
        )
    }
    fn check_opening(left: &[(usize, i32)], right: &[(usize, i32)], seed: u32) -> Vec<Vec<usize>> {
        let mut a = lanes(left, right, seed);
        let mut b = lanes(right, left, seed);
        let mut result = Vec::new();
        for _ in 0..8 {
            let prior: Vec<_> = a.units.iter().map(|u| u.cell).collect();
            a.step();
            b.step();
            let mut used = 0u64;
            for (i, u) in a.units.iter().enumerate() {
                let j = if i < left.len() {
                    i + right.len()
                } else {
                    i - left.len()
                };
                assert_eq!(
                    u.cell,
                    55 - b.units[j].cell,
                    "seed {seed} tick {} slot {i}",
                    a.now
                );
                if u.hp == 0 {
                    continue;
                }
                assert!(DIST[prior[i]][u.cell] <= 1);
                assert_eq!(used & (1 << u.cell), 0);
                used |= 1 << u.cell;
                if prior[i] != u.cell {
                    for (k, &tile) in prior.iter().enumerate() {
                        if u.cell == tile && a.units[k].hp > 0 {
                            assert_eq!(a.side(i), a.side(k));
                            assert_ne!(a.units[k].cell, prior[i]);
                        }
                    }
                }
            }
            if a.now % 2 == 0 {
                result.push(a.units.iter().map(|u| u.cell).collect());
            }
        }
        result
    }

    #[test]
    fn approach_uses_free_side_lanes_around_a_pinned_front() {
        let frames = check_opening(
            &[(15, 3), (0, 16), (10, 18)],
            &[(10, 3), (8, 4), (27, 7)],
            3,
        );
        assert_eq!(frames[0], [31, 36, 39, 24, 23, 33]);
        assert_eq!(frames[1], [31, 30, 39, 24, 23, 33]);
    }
    #[test]
    fn blocked_landing_opens_a_second_route_without_crossing() {
        let frames = check_opening(
            &[(1, 25), (1, 26)],
            &[(38, 1), (4, 2), (41, 3), (27, 7), (30, 21)],
            7,
        );
        assert_eq!(frames[0], [53, 54, 33, 26, 32, 34, 12]);
        assert_eq!(frames[1], [53, 54, 40, 25, 39, 41, 20]);
        assert_eq!(frames[3], [53, 54, 48, 38, 47, 46, 20]);
    }
    #[test]
    fn two_front_units_share_one_crossing() {
        let frames = check_opening(&[(9, 3), (40, 5)], &[(4, 5), (21, 6)], 17);
        assert_eq!(frames[0], [31, 32, 30, 36]);
        assert_eq!(frames[3], [31, 23, 30, 37]);
    }
    #[test]
    fn second_row_yields_to_an_opposing_vanguard() {
        let frames = check_opening(
            &[(15, 4), (0, 8), (10, 14), (29, 16)],
            &[(5, 4), (45, 5)],
            7,
        );
        assert_eq!(frames[0], [31, 36, 35, 37, 23, 30]);
        assert_eq!(frames[1], [31, 36, 29, 37, 23, 30]);
        assert_eq!(frames[3], frames[1]);
    }

    #[test]
    fn intercept_avoids_crowding_a_stationary_frontliner() {
        let frames = check_opening(
            &[(4, 2), (6, 3), (41, 4), (21, 15)],
            &[(6, 3), (26, 4), (4, 5), (21, 6)],
            11,
        );
        assert_eq!(frames[0], [30, 31, 32, 35, 24, 23, 22, 29]);
        assert_eq!(frames[3], frames[0]);
    }

    #[test]
    fn dense_and_asymmetric_deployments_mirror_without_swaps() {
        for seed in 0..192u32 {
            let formation = |offset: u32, count: u32| {
                (0..count)
                    .map(|i| {
                        let key = [4, 6, 9, 10, 20, 21, 27, 41][((i + offset) % 8) as usize];
                        (key, ((offset + 9 * i) % 28) as i32)
                    })
                    .collect::<Vec<_>>()
            };
            let left = formation(seed * 5, 5 + seed % 4);
            let right = formation(1 + seed * 3, 4 + seed % 4);
            check_opening(&left, &right, seed);
        }
    }
}
