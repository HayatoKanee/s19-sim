//! A refresh keeps the next pulse in place. Dead hosts leave a delayed
//! moving effect, not a second champion or an extra player-damage survivor.
use super::{
    hits::{Allocation, Motion},
    *,
};
use crate::{grid::NEIGHBORS, unit::mul_div};

impl Unit {
    fn contagious(&self, t: i32) -> bool {
        self.study
            .as_ref()
            .and_then(|s| s.personal.virus.as_ref())
            .is_some_and(|v| v.until >= t)
    }
    pub(super) fn infect(&mut self, i: usize, total: i32, t: i32) {
        let virus = &mut self
            .study
            .get_or_insert_with(Default::default)
            .personal
            .virus;
        if let Some(v) = virus.as_mut().filter(|v| v.until >= t) {
            v.until = t + 60;
            if total >= v.total {
                v.owner = i;
                v.total = total;
            }
            return;
        }
        *virus = Some(crate::study::progress::Virus {
            owner: i,
            next: t + 4,
            until: t + 60,
            step: 0,
            total,
        });
    }
}
impl Fight {
    pub(super) fn virus_tick(&mut self, j: usize) {
        let t = self.now;
        if let Some(v) = self.units[j]
            .study
            .as_mut()
            .and_then(|s| s.personal.virus.as_mut())
        {
            if t < v.next || t > v.until {
                return;
            }
            let raw = mul_div(v.total, v.step + 1, 15) - mul_div(v.total, v.step, 15);
            v.next = t + 4;
            v.step = (v.step + 1) % 15;
            self.pending[t as usize].push(Hit {
                launch: t,
                ..Hit::new(v.owner, j, raw, true)
            });
        }
    }
    pub(super) fn dead_host(&mut self, j: usize) {
        if self.now >= LIMIT {
            return;
        }
        let v = &self.units[j];
        let Some(infection) = v
            .study
            .as_ref()
            .and_then(|s| s.personal.virus.as_ref())
            .filter(|x| x.until >= self.now)
        else {
            return;
        };
        let i = infection.owner;
        let owner = &self.units[i];
        let raw = mul_div([70, 105, 800][owner.tier], owner.power, 100);
        self.pending[self.now as usize + 1].push(Hit {
            launch: self.now,
            allocate: Allocation::Chase(v.cell as u8),
            motion: Motion::Infect,
            ..Hit::new(i, j, raw, true)
        });
    }
    pub(super) fn chase(&mut self, h: Hit, cell: usize) -> Vec<Hit> {
        let side = self.side(h.dst);
        let foes = self.available(side);
        let Some(goal) = foes
            .iter()
            .copied()
            .filter(|&j| !self.units[j].contagious(self.now))
            .min_by_key(|&j| (DIST[cell][self.units[j].cell], self.units[j].tie))
        else {
            return Vec::new();
        };
        let target = self.units[goal].cell;
        if DIST[cell][target] > 1 {
            if self.now < LIMIT {
                let next = NEIGHBORS[cell]
                    .iter()
                    .copied()
                    .min_by_key(|&p| {
                        (
                            DIST[p][target],
                            radius(p, target),
                            if side == 0 { p } else { 55 - p },
                        )
                    })
                    .unwrap();
                self.pending[self.now as usize + 1].push(Hit {
                    allocate: Allocation::Chase(next as u8),
                    ..h
                });
            }
            return Vec::new();
        }
        foes.into_iter()
            .filter(|&k| DIST[cell][self.units[k].cell] <= 1)
            .map(|dst| Hit {
                dst,
                allocate: Allocation::Single,
                ..h
            })
            .collect()
    }
}
