use super::*;
use crate::rules::RECIPES;
use player::{DRAFT, EQUIP, UPGRADE};
use std::cmp::Reverse;
fn rating(p: &Piece) -> i32 {
    (4 + RULES.units[p.0].cost) << (p.1 - 1)
}
fn row(p: &Piece) -> i32 {
    let s = &RULES.units[p.0];
    if s.has(1) || s.has(8) || s.has(14) {
        0
    } else if s.has(3) || s.has(11) || s.has(16) || s.has(17) || s.has(21) {
        3
    } else {
        1
    }
}
#[derive(Clone, Copy)]
pub enum Policy {
    Baseline,
    Hold,
    Random,
}
impl Game {
    pub fn choose(&mut self, i: usize, policy: Policy) -> usize {
        let legal = self.legal(i);
        let p = &mut self.players[i];
        match policy {
            Policy::Hold => return legal[0],
            Policy::Random => {
                return if legal[0] == 0 && p.policy.tie() < 1 << 51 {
                    0
                } else {
                    legal[p.policy.below(legal.len())]
                }
            }
            Policy::Baseline => (),
        }
        // The default policy always takes the first equally valued offer.
        if !self.offers.is_empty() {
            return DRAFT;
        }
        if !p.upgrades.is_empty() {
            return UPGRADE;
        }
        if legal[0] == special_shop::SKIP {
            return legal
                .iter()
                .copied()
                .find(|id| (special_shop::BUY..special_shop::SKIP).contains(id))
                .unwrap_or(special_shop::SKIP);
        }
        if (seat::PICK_ITEM..=prizes::CASH_OUT).contains(&legal[0]) {
            return legal[0];
        }
        let reserve = if p.hp > 35 { 30 } else { 0 };
        let worst = p.board.iter().enumerate().min_by_key(|(_, u)| rating(u));
        if let Some((best, u)) = p
            .bench
            .iter()
            .enumerate()
            .max_by_key(|(idx, u)| (rating(u), Reverse(*idx)))
        {
            if legal.contains(&(28 + best)) {
                return 28 + best;
            }
            if let Some((idx, v)) = worst {
                let swap = seat::swap_action(best, idx);
                if rating(u) > rating(v) && legal.contains(&swap) {
                    return swap;
                }
            }
            if p.career.is_some() {
                if let Some((idx, _)) = p
                    .bench
                    .iter()
                    .enumerate()
                    .filter(|(idx, _)| legal.contains(&(28 + idx)))
                    .max_by_key(|(idx, u)| (rating(u), Reverse(*idx)))
                {
                    return 28 + idx;
                }
            }
        }
        if p.career.is_some() {
            if legal.contains(&choices::FEATURE) {
                let gear = p.named_items().unwrap();
                let counts = crate::study::lineup::grouped(
                    &p.board,
                    &gear,
                    crate::combat::Model::Calibrated,
                );
                let k = choices::BANDS
                    .iter()
                    .enumerate()
                    .max_by_key(|(i, band)| (counts[band.group().unwrap()], Reverse(*i)))
                    .unwrap()
                    .0;
                return choices::FEATURE + k;
            }
            if legal.contains(&choices::SELL_MEEP) {
                return choices::SELL_MEEP;
            }
            if let Some(&id) = legal
                .iter()
                .filter(|&&k| (choices::FIRST..choices::SELL_MEEP).contains(&k))
                .max_by_key(|&&k| rating(&p.board[(k - choices::FIRST) % seat::WIDTH]))
            {
                return id;
            }
        }
        if legal.contains(&seat::BUY_INSTRUMENT) {
            return seat::BUY_INSTRUMENT;
        }
        if p.career.as_ref().is_some_and(|c| c.account.free_rolls > 0) && legal.contains(&1) {
            return 1;
        }
        let mut offer = None;
        for (slot, &key) in p.shop.iter().enumerate() {
            let Some(k) = key else { continue };
            let id = slot + 4;
            if !legal.contains(&id) {
                continue;
            }
            let pairs = p.pairs(k);
            if pairs == 2 {
                return id;
            }
            let cost = RULES.units[k].cost;
            let value = cost + 4;
            if p.board.len() < p.level
                || p.bench.len() < 7
                    && (pairs > 0 || worst.is_none_or(|(_, u)| value > rating(u)))
                    && p.gold - cost >= reserve
            {
                offer = offer.max(Some((pairs, value, id)));
            }
        }
        if let Some((_, _, id)) = offer {
            return id;
        }
        if p.gold >= reserve + 4 && legal.contains(&2) {
            return 2;
        }
        if p.gold >= reserve + 2 && p.bench.len() < 8 && legal.contains(&1) {
            return 1;
        }
        if let Some(&item) = p.bag.first() {
            let desired = if matches!(RECIPES[item][0], 1 | 2) {
                0
            } else {
                3
            };
            if let Some((j, _)) = p
                .board
                .iter()
                .enumerate()
                .filter(|(j, _)| legal.contains(&(EQUIP + j)))
                .max_by_key(|(j, u)| {
                    (
                        u.3.iter().any(|&id| id < 4),
                        row(u) == desired,
                        rating(u),
                        Reverse(*j),
                    )
                })
            {
                return EQUIP + j;
            }
        }
        if let Some(c) = &p.career {
            if let Some(action) = legal
                .iter()
                .copied()
                .filter(|&id| {
                    if !(seat::USE_ITEM..seat::EXTRA_MOVE).contains(&id) {
                        return false;
                    }
                    let item = c.bag[(id - seat::USE_ITEM) / seat::WIDTH];
                    !matches!(item, 140..=142 | 154)
                })
                .max_by_key(|&id| {
                    let i = (id - seat::USE_ITEM) % seat::WIDTH;
                    let n = (id - seat::USE_ITEM) / seat::WIDTH;
                    (
                        c.board[i].items.iter().any(|&id| id <= 10) && c.bag[n] <= 10,
                        rating(&p.board[i]),
                        Reverse(id),
                    )
                })
            {
                return action;
            }
        }
        if let Some(c) = &p.career {
            let trip = c.tracks.iter().any(|t| t.id == 304 && t.count < 33);
            if trip || c.account.cards().contains(&177) {
                // Send spare one-star singles only. Keep pairs and items.
                let end = if trip { 8 } else { 6 };
                if let Some(slot) = (end..=8).find(|s| p.bench.iter().all(|v| v.2 != -1 - s)) {
                    if let Some((i, _)) = p
                        .bench
                        .iter()
                        .enumerate()
                        .filter(|(i, v)| {
                            v.2 > -1 - end
                                && v.1 == 1
                                && c.bench[*i].items.is_empty()
                                && p.pairs(v.0) == 1
                        })
                        .min_by_key(|(_, v)| rating(v))
                    {
                        let action = bench::MOVE_SLOT + 9 * i + slot as usize;
                        if legal.contains(&action) {
                            return action;
                        }
                    }
                }
            }
        }
        let mut settled = 0u32;
        let mut occupied = 0u32;
        for p in &p.board {
            occupied |= 1 << p.2;
            if p.2 / 7 == row(p) {
                settled |= 1 << p.2
            }
        }
        for (idx, u) in p.board.iter().enumerate() {
            if settled & (1 << u.2) != 0 {
                continue;
            }
            let candidates = [3, 2, 4, 1, 5, 0, 6].map(|c| row(u) * 7 + c);
            if let Some(cell) = candidates
                .iter()
                .filter(|&&c| settled & (1 << c) == 0)
                .min_by_key(|&&c| occupied & (1 << c) != 0)
            {
                return seat::move_start(idx) + *cell as usize;
            }
        }
        0
    }
}
