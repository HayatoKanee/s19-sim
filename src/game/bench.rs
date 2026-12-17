//! Physical bench positions for effects that refer to the rightmost slot.
//! The vector index remains the action index. Negative locations -1 through
//! -9 identify slots from left to right on seats that need this distinction.
use super::{player::copies, rewards::Draw, *};
use crate::season::{
    armory::Kind,
    items::{grant, Holder},
};

pub(super) const MOVE_SLOT: usize = 21000;

pub(super) fn sale_value(p: &Piece) -> i32 {
    let cost = RULES.units[p.0].cost;
    let n = copies(p);
    n * cost - i32::from(n > 1 && cost > 1)
}

impl Player {
    fn numbered_bench(&self) -> bool {
        self.career.as_ref().is_some_and(|c| {
            c.tracks
                .iter()
                .any(|t| t.id == 177 || (t.id == 304 && t.count < 33))
        })
    }
    pub(super) fn align_bench(&mut self) {
        if !self.numbered_bench() {
            return;
        }
        // A new arrival has -1 until the next settlement. Preserve the slots
        // of earlier arrivals and fill the leftmost vacancy for each conflict.
        let mut occupied = 0u16;
        let mut vacant = 0u16;
        for (i, p) in self.bench.iter().enumerate() {
            let slot = -p.2 - 1;
            if !(0..9).contains(&slot) || occupied & (1 << slot) != 0 {
                vacant |= 1 << i;
            } else {
                occupied |= 1 << slot;
            }
        }
        for (i, p) in self.bench.iter_mut().enumerate() {
            if vacant & (1 << i) != 0 {
                let k = occupied.trailing_ones();
                debug_assert!(k < 9);
                p.2 = -1 - (k as i32);
                occupied |= 1 << k;
            }
        }
    }
    pub(super) fn bench_actions(&self, actions: &mut Vec<usize>) {
        if !self.numbered_bench() {
            return;
        }
        for (i, p) in self.bench.iter().enumerate() {
            for slot in 0..9 {
                if p.2 != -1 - slot as i32 {
                    actions.push(MOVE_SLOT + 9 * i + slot);
                }
            }
        }
    }
    pub(super) fn move_bench_slot(&mut self, action: usize) {
        let index = (action - MOVE_SLOT) / 9;
        let to = -1 - ((action - MOVE_SLOT) % 9) as i32;
        let old = self.bench[index].2;
        if let Some(o) = self.bench.iter_mut().find(|p| p.2 == to) {
            o.2 = old;
        }
        self.bench[index].2 = to;
    }

    pub(super) fn bench_round(&mut self, stock: &mut [i32; 94]) {
        if !self.numbered_bench() {
            return;
        }
        self.align_bench();
        let c = self.career.as_mut().unwrap();
        if let Some(trip) = c.tracks.iter_mut().find(|t| t.id == 304 && t.count < 33) {
            if let Some(i) = self.bench.iter().position(|p| p.2 == -9) {
                let p = self.bench.remove(i);
                let mut h = c.bench.remove(i);
                stock[p.0] += copies(&p);
                h.withdraw(&mut c.bag);
                for item in h.items {
                    grant(&mut c.bag, item);
                }
                trip.count = (i32::from(trip.count) + sale_value(&p)).min(33) as u16;
                if trip.count == 33 {
                    self.gold += 15;
                    c.draws.extend([Draw::Tier(5); 2]);
                    c.offer_armory(Kind::Component);
                    grant(&mut c.bag, 148);
                }
            }
            return;
        }
        let mut changed = Vec::new();
        for cell in [-7, -8, -9] {
            let Some(i) = self.bench.iter().position(|p| p.2 == cell) else {
                continue;
            };
            let p = &mut self.bench[i];
            let old = p.0;
            let copies = copies(p);
            let cost = RULES.units[old].cost;
            let pool = RULES
                .units
                .iter()
                .filter(|v| {
                    v.key != old
                        && v.cost == cost
                        && (!v.gated || self.unlocked[v.key])
                        && stock[v.key] >= copies
                })
                .map(|v| v.key)
                .collect::<Vec<_>>();
            if pool.is_empty() {
                continue;
            }
            let k = pool[c.market.below(pool.len())];
            stock[old] += copies;
            stock[k] -= copies;
            p.0 = k;
            // The equipment follows the piece. Champion-specific counters
            // and temporary quest credit do not transfer to a new identity.
            let prior = std::mem::take(&mut c.bench[i]);
            let mut next = Holder {
                boosts: prior.boosts,
                ..Default::default()
            };
            for item in prior.items {
                if next.attach(k, item).is_err() {
                    grant(&mut c.bag, item);
                } else if item == 80 {
                    next.hats = prior.hats;
                }
            }
            c.bench[i] = next;
            changed.push((k, p.1));
        }
        // Transform all slots together, then resolve any resulting merges.
        changed.sort_unstable();
        changed.dedup();
        for (k, rank) in changed {
            self.merge_copies(k, rank);
        }
    }
}
