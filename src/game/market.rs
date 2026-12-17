use super::*;
use player::copies;
fn weighted(rng: &mut Random, weights: &[i32]) -> Option<usize> {
    let total: i32 = weights.iter().sum();
    if total == 0 {
        return None;
    }
    let draw = rng.tie() as f64 / ((1u64 << 53) as f64) * total as f64;
    let mut sum = 0;
    weights.iter().position(|&w| {
        sum += w;
        (sum as f64) > draw
    })
}

impl Game {
    pub(super) fn release(&mut self, i: usize, leaving: bool) {
        let p = &mut self.players[i];
        let mut seen = [false; 94];
        for k in std::mem::take(&mut p.shop).into_iter().flatten() {
            self.stock[k] += 1;
            if RULES.units[k].gated && !seen[k] && !p.board.iter().chain(&p.bench).any(|u| u.0 == k)
            {
                p.ignored[k] = 4.min(p.ignored[k] + 1);
            }
            seen[k] = true
        }
        if leaving {
            if let Some(c) = &mut p.career {
                for k in c.four_shop.drain(..) {
                    self.stock[k] += 3;
                }
                c.board.clear();
                c.bench.clear();
                c.attraction_ready = false;
                if let Some((key, _)) = c.attraction.take() {
                    self.stock[key] += 1;
                }
                for (u, _) in c.overflow.drain(..) {
                    self.stock[u.0] += copies(&u);
                }
            }
            for u in p.board.drain(..).chain(p.bench.drain(..)) {
                self.stock[u.0] += copies(&u)
            }
        }
    }
    pub(super) fn refresh(&mut self, seats: &mut [usize]) {
        if seats.is_empty() {
            return;
        }
        let mut unlocked = [0; 94];
        for i in self.live() {
            for (k, &yes) in self.players[i].unlocked.iter().enumerate() {
                unlocked[k] += i32::from(yes)
            }
        }
        for &i in seats.iter() {
            self.release(i, false)
        }
        self.order.shuffle(seats);
        for &i in seats.iter() {
            let p = &mut self.players[i];
            if let Some(c) = &mut p.career {
                c.rolled = true;
                c.quests.refresh(&p.board, p.level, &mut c.market);
            }
            let mut held = [0; 94];
            for u in p.board.iter().chain(&p.bench) {
                held[u.0] += copies(u)
            }
            if p.pending.first().is_some_and(|&k| self.stock[k] > 0) {
                let k = p.pending.remove(0);
                p.shop[4] = Some(k);
                self.stock[k] -= 1
            }
            let mut odds = RULES.odds[p.level.min(10)];
            for slot in &mut p.shop {
                if slot.is_some() {
                    continue;
                }
                while let Some(tier) = weighted(&mut p.draws, &odds) {
                    let (a, b) = [(0, 15), (15, 33), (33, 49), (49, 71), (71, 94)][tier];
                    let mut weights = [0; 23];
                    for k in a..b {
                        let mut pct = 100;
                        if RULES.units[k].gated {
                            if !p.unlocked[k] {
                                continue;
                            }
                            if held[k] == 0 {
                                pct -= 20 * p.ignored[k]
                            }
                            if tier >= 3 && held[k] >= 3 && unlocked[k] < 4 {
                                pct /= 2
                            }
                        }
                        weights[k - a] = pct * self.stock[k]
                    }
                    if let Some(j) = weighted(&mut p.draws, &weights[..b - a]) {
                        *slot = Some(a + j);
                        self.stock[a + j] -= 1;
                        break;
                    }
                    odds[tier] = 0
                }
            }
        }
    }
}
