//! A one-purchase shop reserves three real copies per offered unit. Its
//! contents are separate from the current row and do not count as a refresh.
use super::*;
pub(super) const BUY: usize = 540;
pub(super) const SKIP: usize = 545;
const PRICE: i32 = 12;

impl Player {
    pub(super) fn offer_fours(&mut self, stock: &mut [i32; 94]) {
        let c = self.career.as_mut().unwrap();
        let mut pool = RULES
            .units
            .iter()
            .filter(|u| u.cost == 4 && (!u.gated || self.unlocked[u.key]) && stock[u.key] >= 3)
            .map(|u| u.key)
            .collect::<Vec<_>>();
        c.cards.shuffle(&mut pool);
        pool.truncate(5);
        for &k in &pool {
            stock[k] -= 3;
        }
        if pool.is_empty() {
            c.pending_rewards.push("unavailable:230".into());
        }
        c.four_shop = pool;
    }

    pub(super) fn four_actions(&self) -> Vec<usize> {
        let c = self.career.as_ref().unwrap();
        let mut actions = vec![SKIP];
        if self.gold >= PRICE {
            for (i, &k) in c.four_shop.iter().enumerate() {
                let instant_merge = !c.account.cards().contains(&44)
                    && self
                        .board
                        .iter()
                        .chain(&self.bench)
                        .filter(|p| p.0 == k && p.1 == 2)
                        .count()
                        >= 2;
                if self.bench.len() < 9 || instant_merge {
                    actions.push(BUY + i);
                }
            }
        }
        if self.bench.len() >= 9 || self.gold < PRICE {
            actions.extend(19..19 + self.bench.len());
        }
        actions
    }

    pub(super) fn settle_fours(&mut self, id: usize, stock: &mut [i32; 94]) {
        let c = self.career.as_mut().unwrap();
        let choices = std::mem::take(&mut c.four_shop);
        for (i, &key) in choices.iter().enumerate() {
            if id != BUY + i {
                stock[key] += 3;
            }
        }
        if id != SKIP {
            let k = choices[id - BUY];
            self.gold -= PRICE;
            self.ignored[k] = 0;
            c.account.bought = true;
            c.purchased(k);
            self.receive_ranked(k, 2);
            self.items();
        }
    }
}
