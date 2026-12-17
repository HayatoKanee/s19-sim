//! Permanent roster transformation uses the same stock and equipment bag as
//! purchases. No new units are minted if a promoted replacement is scarce.
use super::{player::copies, *};
use crate::season::items::{grant, reroll};

impl Player {
    pub(super) fn transform_board(&mut self, reforge: bool, stock: &mut [i32; 94]) {
        let c = self.career.as_mut().unwrap();
        let mut applied = Vec::new();
        if reforge {
            // Reforge the bench and equipped items once. Consumables and
            // contracts stay consumables and never become equipment.
            for item in &mut c.bag {
                if *item <= 139 {
                    *item = reroll(*item, &mut c.items);
                }
            }
            for h in c
                .board
                .iter_mut()
                .chain(&mut c.bench)
                .chain(c.overflow.iter_mut().map(|(_, h)| h))
            {
                for item in h.items.drain(..) {
                    grant(&mut c.bag, reroll(item, &mut c.items));
                }
                h.hats = 0;
                h.caps = 0;
                h.blades = 0;
                h.intervals = 0;
            }
        }
        // Work backwards from expensive cards, so the pool includes cards
        // released by the previous cost band. Keep the original deployment.
        let mut order = (0..self.board.len()).collect::<Vec<_>>();
        order.sort_by_key(|&i| {
            (
                std::cmp::Reverse(RULES.units[self.board[i].0].cost),
                self.board[i].2,
            )
        });
        for i in order {
            let p = &mut self.board[i];
            let step = RULES.units[p.0].cost + 1;
            if step > 5 {
                continue;
            }
            let n = copies(p);
            let pool = RULES
                .units
                .iter()
                .filter(|u| {
                    u.cost == step && (!u.gated || self.unlocked[u.key]) && stock[u.key] >= n
                })
                .map(|u| u.key)
                .collect::<Vec<_>>();
            if pool.is_empty() {
                c.pending_rewards.push(format!("transform_stock:{}", p.2));
                continue;
            }
            let key = pool[c.rewards.below(pool.len())];
            stock[p.0] += n;
            stock[key] -= n;
            applied.push((p.2, p.0, key));
            p.0 = key;
            let old = std::mem::take(&mut c.board[i]);
            let h = &mut c.board[i];
            h.boosts = old.boosts;
            for item in old.items {
                if h.attach(key, item).is_err() {
                    grant(&mut c.bag, item);
                } else if item == 80 {
                    h.hats = old.hats;
                }
            }
        }
        if reforge {
            grant(&mut c.bag, 14 + c.rewards.below(36) as u16);
        }
        let targets = applied.iter().map(|&(_, _, k)| k).collect::<Vec<_>>();
        c.transformed = applied;
        for key in targets {
            self.merge_copies(key, 1);
            self.merge_copies(key, 2);
        }
    }
}
