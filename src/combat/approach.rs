//! Optional opening study, isolated from client v4 matches and replays.
use super::*;
use crate::grid::NEIGHBORS;

fn within(p: usize, goal: usize, reach: i32) -> bool {
    if reach == 4 {
        radius(p, goal) < 100
    } else {
        DIST[p][goal] <= reach
    }
}
pub(super) fn walk(
    start: usize,
    goal: usize,
    reach: i32,
    mut seen: u64,
    reverse: bool,
    model: Model,
) -> Option<(usize, Option<usize>)> {
    if within(start, goal, reach) {
        return Some((0, None));
    }
    let order = crate::grid::toward(goal, reverse, true);
    let mut queue = [(0, 0); 56];
    queue[0] = (start, start);
    seen |= 1 << start;
    let (mut head, mut end, mut depth) = (0, 1, 0);
    while head < end {
        depth += 1;
        let layer = end;
        while head < layer {
            let (p, first) = queue[head];
            head += 1;
            for n in order[p].cells() {
                if seen & (1 << n) != 0 {
                    continue;
                }
                seen |= 1 << n;
                queue[end] = (n, if p == start { n } else { first });
                end += 1
            }
        }
        if let Some(&(_, first)) = queue[layer..end]
            .iter()
            .filter(|&&(n, _)| within(n, goal, reach))
            .min_by_key(|&&(n, _)| {
                // Long shots and a melee detour around a blocker prefer
                // the forward attack hex, without adding a step.
                let forward =
                    reach >= 4 || (reach == 1 && depth > 1 && DIST[start][goal] <= depth as i32);
                (
                    radius(start, n),
                    if reverse ^ (model == Model::Calibrated && forward) {
                        n
                    } else {
                        55 - n
                    },
                )
            })
        {
            return Some((depth, Some(first)));
        }
    }
    None
}

impl Fight {
    pub(super) fn study_aim(&mut self, i: usize, foes: &[usize], occupied: u64) -> Option<usize> {
        let u = &self.units[i];
        let reach = if u.hero && matches!(u.key, 4 | 6) && u.ready(self.now) {
            u.reach().min(3)
        } else {
            u.reach()
        };
        let visible = |j: usize| self.may_focus(i, j, u.ready(self.now));
        if u.target.is_some_and(|j| {
            visible(j) && foes.contains(&j) && within(u.cell, self.units[j].cell, reach)
        }) {
            return None;
        }
        let choices: Vec<_> = foes
            .iter()
            .filter(|&&j| visible(j))
            .filter_map(|&j| {
                let v = &self.units[j];
                let (steps, first) = walk(
                    u.cell,
                    v.cell,
                    reach,
                    occupied,
                    self.side(i) == 1,
                    self.model,
                )?;
                let priority = match v.stats().role {
                    Role::Tank => 0,
                    Role::Assassin => 2,
                    _ => 1,
                };
                let rank = (
                    steps,
                    self.dist(i, j),
                    radius(u.cell, v.cell),
                    priority,
                    u.target != Some(j),
                    v.tie,
                    self.slot[j],
                );
                Some((rank, j, first))
            })
            .collect();
        let Some(&(rank, anchor, step)) = choices.iter().min() else {
            self.units[i].target = None;
            return None;
        };
        let (_, best, first) = choices
            .into_iter()
            .filter(|(r, j, _)| {
                r.0 == rank.0 && r.1 == rank.1 && r.3 < rank.3 && self.dist(anchor, *j) == 1
            })
            .min_by_key(|(r, _, _)| (r.3, *r))
            .unwrap_or((rank, anchor, step));
        // Hold a short step while an enemy can enter range this tick.
        if reach == 4
            && self.now == 1
            && first.is_some()
            && (self.model != Model::Calibrated || rank.0 == 1)
        {
            self.units[i].target = None;
            return None;
        }
        self.units[i].target = Some(best);
        first
    }
}

impl Fight {
    // A frontliner adjacent to a reviving Olaf can hold that tile.
    // A second visible target in reach takes precedence over waiting.
    pub(super) fn wait_on_revive(&self, i: usize, foes: &[usize]) -> bool {
        let u = &self.units[i];
        u.reach() == 1
            && u.target.is_some_and(|j| {
                self.units[j].fading && self.units[j].recovery > self.now && self.dist(i, j) == 1
            })
            && !foes.iter().any(|&j| self.dist(i, j) <= 1)
    }

    pub(super) fn movement_due(&self, i: usize) -> bool {
        let t = self.now;
        let u = &self.units[i];
        if self.model == Model::Calibrated && (self.ot > 0 || (u.key == 81 && u.casts > 0)) {
            return true;
        }
        if self.model == Model::Calibrated
            && u.key == 49
            && u.casts >= if u.tier == 2 { 2 } else { 4 }
        {
            return true;
        }
        if self.model == Model::ClientV4 {
            return t % 2 == 1;
        }
        // Opening approach only. Quarter-second opportunities derived from
        // observed first steps. Resume normal cadence once engaged.
        if self.model == Model::Calibrated && u.attacks == 0 && u.casts == 0 {
            if u.wears(Gear::TheIndomitable) {
                return t % 4 == 1;
            }
            if u.wears(Gear::Mittens) || u.study.as_ref().is_some_and(|s| s.benefits.flight > 0) {
                return true;
            }
            match u.stats().role {
                Role::Tank => return t % 2 == 1,
                Role::Fighter => return t % 4 != 3,
                _ => (),
            }
        }
        t % 4 != 2
    }

    // For a rear melee unit there's a difference between closing on a
    // stationary enemy and meeting an advancing one. Only an uncontested
    // vanguard destination may be used as a projected enemy position.
    pub(super) fn intercept(&mut self, moves: &mut [(usize, usize)], occupied: u64) {
        if moves.len() < 2 {
            return;
        }
        let mut claims = [0u8; 56];
        for &(p, _) in moves.iter() {
            claims[p] += 1;
        }
        let front = |p: usize| matches!(p / 7, 3 | 4);
        let advancing: Vec<_> = moves
            .iter()
            .copied()
            .filter(|&(p, j)| claims[p] == 1 && front(self.units[j].cell) && front(p))
            .collect();
        if advancing.is_empty() {
            return;
        }
        moves.sort_unstable_by_key(|&(_, i)| self.slot[i]);
        for (step, i) in moves {
            let i = *i;
            let u = &self.units[i];
            if front(u.cell) || u.reach() != 1 {
                continue;
            }
            let Some(j) = u.target else { continue };
            let goal = advancing
                .iter()
                .find(|&&(_, k)| k == j)
                .map_or(self.units[j].cell, |v| v.0);
            let side = self.side(i);
            let best = advancing
                .iter()
                .copied()
                .filter(|&(p, k)| {
                    side != self.side(k)
                        && DIST[u.cell][p] == 2
                        && ((DIST[u.cell][goal] > 2) || (claims[*step] > 1 && k == j))
                })
                .min_by_key(|&(p, k)| (radius(u.cell, p), self.units[k].tie, self.slot[k]));
            if let Some((p, k)) = best {
                let next = NEIGHBORS[u.cell]
                    .iter()
                    .copied()
                    .filter(|&n| {
                        DIST[n][p] == 1
                            && occupied & (1 << n) == 0
                            && (claims[n] == 0 || (n == *step && claims[n] == 1))
                    })
                    .min_by_key(|&n| {
                        let neighbors = self.sides[side]
                            .iter()
                            .filter(|&&k| {
                                k != i
                                    && self.units[k].hp > 0
                                    && self.units[k].reach() == 1
                                    && DIST[n][self.units[k].cell] == 1
                            })
                            .count();
                        (
                            neighbors,
                            n != *step,
                            radius(n, p),
                            if side == 0 { n } else { 55 - n },
                        )
                    });
                if let Some(n) = next {
                    self.units[i].target = Some(k);
                    claims[*step] -= 1;
                    *step = n;
                    claims[n] += 1;
                }
            }
        }
    }

    // Only an allied winner of a contested step can free a tile this tick.
    // Resolve the closest frontliners first. Every mover retains a reserved
    // fallback, so a chain cannot claim the same tile twice or swap places.
    pub(super) fn follow(&self, moves: &mut [(usize, usize)], occupied: u64) {
        if moves.len() < 2 {
            return;
        }
        moves.sort_unstable_by_key(|&(_, i)| {
            let u = &self.units[i];
            (
                u.target.map_or(56, |j| radius(u.cell, self.units[j].cell)),
                self.slot[i],
            )
        });
        let mut free = [0u64; 2];
        let mut reserved = moves.iter().fold(0u64, |mask, (p, _)| mask | (1 << p));
        for (dest, i) in moves {
            let u = &self.units[*i];
            let side = self.side(*i);
            let vacancies = free[side] & !reserved;
            reserved &= !(1 << *dest);
            if vacancies != 0 {
                if let Some(j) = u.target {
                    let goal = self.units[j].cell;
                    let mask = (occupied & !vacancies) | reserved;
                    if let Some((_, Some(step))) =
                        walk(u.cell, goal, u.reach(), mask, side == 1, self.model)
                    {
                        if (1 << step) & vacancies != 0
                            && step / 7 == u.cell / 7
                            && radius(step, goal) < radius(*dest, goal)
                        {
                            *dest = step;
                        }
                    }
                }
            }
            reserved |= 1 << *dest;
            if *dest / 7 == u.cell / 7 {
                free[side] |= 1 << u.cell;
            }
        }
    }
}
