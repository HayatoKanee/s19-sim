//! Effects with separate impact packets in the five-cost and quest pool.
use super::{hits::Allocation, *};
use crate::unit::mul_div;

impl Fight {
    pub(super) fn feathers(&mut self, h: Hit, count: i32) -> Vec<Hit> {
        if self.units[h.src].hp <= 0 {
            return Vec::new();
        }
        let original = h.src < self.ordinary;
        let side = self.side(h.dst);
        let mut nearby = self.nearest(h.dst, &self.available(side));
        nearby.retain(|&k| self.dist(k, h.dst) <= if original { 2 } else { 1 });
        if let Some(&center) = nearby.first() {
            self.land(h.src, center)
        }
        let len = nearby.len();
        nearby
            .into_iter()
            .cycle()
            .take(count as usize)
            .enumerate()
            .map(|(idx, k)| {
                let n = idx as i32;
                let raw = mul_div(h.raw, n + 1, count) - mul_div(h.raw, n, count);
                Hit {
                    dst: k,
                    raw,
                    stun: if original && idx < len { 2 } else { 0 },
                    allocate: Allocation::Single,
                    ..h
                }
            })
            .collect()
    }
}

impl Fight {
    pub(super) fn finale(
        &mut self,
        i: usize,
        j: usize,
        foes: &[usize],
        power: i32,
        critical: bool,
    ) {
        let u = &self.units[i];
        let (key, z, p, casts, delay) = (u.key, u.tier, u.power, u.casts, u.stats().delay);
        let crit = u.crit_percent();
        let scale = |raw| {
            if critical {
                mul_div(raw, crit, 100)
            } else {
                raw
            }
        };
        match key {
            85 => self.queue(
                Hit {
                    critical,
                    motion: hits::Motion::Infect,
                    allocate: Allocation::Falloff(self.units[j].cell as u8, 20),
                    ..Hit::new(i, j, power, true)
                },
                delay,
            ),
            88 => {
                let nearest = self.nearest(i, foes);
                for &k in nearest.iter().take(3) {
                    self.queue(
                        Hit {
                            critical,
                            motion: hits::Motion::Captivate,
                            ..Hit::new(i, k, power, true)
                        },
                        delay,
                    );
                }
                if z == 2 || casts % 5 == 0 {
                    let amount = scale(mul_div([400, 640, 9999][z], p, 100));
                    let center = self.best_cluster(i, foes).unwrap_or(j);
                    self.queue(
                        Hit {
                            critical,
                            allocate: Allocation::Falloff(self.units[center].cell as u8, 10),
                            ..Hit::new(i, center, amount, true)
                        },
                        delay + 1,
                    );
                }
            }
            90 => {
                let spell = scale(mul_div([650, 1000, 3000][z], p, 100));
                let hit = scale(u.mixed([35, 55, 250, 0], [0; 4]));
                for (physical, raw) in [(true, power), (false, spell)] {
                    self.queue(
                        Hit {
                            critical,
                            stun: if physical { 4 } else { 0 },
                            allocate: Allocation::Split(20),
                            ..Hit::new(i, j, raw, !physical)
                        },
                        delay,
                    );
                }
                if casts == 1 {
                    self.queue(
                        Hit {
                            allocate: Allocation::Chorus,
                            ..Hit::new(i, j, 0, false)
                        },
                        delay,
                    );
                }
                // Four waves, each with eight independent physical contacts.
                for n in 1..=4 {
                    self.queue(
                        Hit {
                            critical,
                            allocate: Allocation::Band,
                            ..Hit::new(i, j, hit, false)
                        },
                        delay + 4 * n,
                    );
                }
            }
            93 => self.queue(
                Hit {
                    critical,
                    stun: crate::study::calibrated::control(key, z, 8),
                    allocate: Allocation::Split(20),
                    ..Hit::new(i, j, power, true)
                },
                delay,
            ),
            _ => unreachable!(),
        }
    }
    pub(super) fn chorus(&mut self, i: usize) {
        if self.units[i].hp == 0 {
            return;
        }
        let amount = [5, 5, 30][self.units[i].tier];
        for j in self.available(1 - self.side(i)) {
            let [u, v] = self.units.get_disjoint_mut([i, j]).unwrap();
            let crit = (amount as usize).min(v.crit);
            let speed = round(v.stats().speed * amount).min(v.tempo.saturating_sub(1).max(0));
            let ad = amount.min((100 + v.bonus).max(0));
            let ap = amount.min(v.power.max(0));
            v.crit -= crit;
            v.bonus -= ad;
            v.power -= ap;
            v.tempo -= speed;
            u.crit += crit;
            u.bonus += ad;
            u.power += ap;
            u.tempo += round(u.stats().speed * amount);
        }
    }
}
