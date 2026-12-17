//! Season-only decisions. A measured opening is never filled by the
//! baseline policy. A selector can be spent once per distinct holder.
use super::{seat::Seat, *};
use crate::{
    combat::{Band, Gear},
    season::{
        armory::{recommended, Kind},
        items::{grant, item, Holder},
    },
};

pub(super) const FEATURE: usize = 528;
pub(super) const BANDS: [Band; 5] = [
    Band::Heartsteel,
    Band::IonicSpark,
    Band::Kda,
    Band::Pentakill,
    Band::TrueDamage,
];
pub(super) const FIRST: usize = 810;
pub(super) const SECOND: usize = 838;
pub(super) const SELL_MEEP: usize = 866;

#[derive(Default, Serialize)]
pub(super) struct Selectors {
    pub bias: [Option<usize>; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub band: Option<Band>,
    pub horn: bool,
    pub meeps: u16,
    pub scroll: bool,
    pub beast: bool,
    pub losses: u8,
    pub ascended: bool,
    pub neutral: bool,
}
impl Seat {
    pub(super) fn select_actions(&self, board: &[Piece], ids: &mut Vec<usize>) {
        if self.selectors.meeps > 0 {
            ids.push(SELL_MEEP);
        }
        if self.plan.guest_band.is_none()
            && !self.plan.heart_guest
            && self.selectors.band.is_none()
            && board.iter().filter(|p| p.0 == 93).count() == 1
        {
            ids.extend(FEATURE..FEATURE + BANDS.len());
        }
        if board.len() < 3 {
            return;
        }
        let mut distinct = 0u128;
        let guest = self.feature(board) == Band::Heartsteel;
        let eligible = |i: usize| {
            let k = board[i].0;
            RULES.units[k].has(6) || self.board[i].group(6) || (k == 93 && guest)
        };
        for (i, p) in board.iter().enumerate() {
            if eligible(i) {
                distinct |= 1 << p.0;
            }
        }
        let observed = self.plan.bias;
        let selected = self.selectors.bias;
        let active = |k: &usize| {
            distinct & (1 << *k) != 0 && board.iter().filter(|p| p.0 == *k).count() == 1
        };
        let first = observed[0].or(selected[0]).filter(active);
        let second = observed[1].or(selected[1]).filter(active);
        let action = match distinct.count_ones() {
            3.. if first.is_none() && observed[0].is_none() => FIRST,
            5.. if first.is_some() && second.is_none() && observed[1].is_none() => SECOND,
            _ => return,
        };
        for (i, u) in board.iter().enumerate() {
            if eligible(i) && active(&u.0) && Some(u.0) != first && Some(u.0) != second {
                ids.push(action + i);
            }
        }
    }
    pub(super) fn special_items(&mut self, board: &[Piece]) {
        if !self.selectors.horn && board.iter().any(|u| u.0 == 34) {
            self.selectors.horn = true;
            grant(&mut self.bag, 174);
        }
        if !self.selectors.scroll && board.len() >= 4 {
            let n = board
                .iter()
                .zip(&self.board)
                .filter(|(p, h)| RULES.units[p.0].has(26) || h.group(26))
                .fold(0u128, |m, (p, _)| m | 1 << p.0)
                .count_ones();
            if n >= 4 {
                self.selectors.scroll = true;
                self.offer_armory(Kind::Scroll);
            }
        }
    }
    pub(super) fn loadouts(&mut self, board: &[Piece]) -> Vec<Vec<Gear>> {
        self.board
            .iter()
            .zip(board)
            .map(|(h, p)| {
                let mut v = h.loadout(&mut self.items);
                if self.selectors.neutral {
                    v.retain(|g| *g != Gear::Horn);
                }
                if h.items.contains(&167) && RULES.units[p.0].has(26) {
                    let mut pool = recommended(p.0)
                        .iter()
                        .copied()
                        .filter_map(|id| item(id)?.gear)
                        .filter(|g| v.iter().all(|w| !g.conflicts(*w)))
                        .collect::<Vec<_>>();
                    self.items.shuffle(&mut pool);
                    if let Some(g) = pool.first() {
                        v.push(*g);
                    }
                }
                v
            })
            .collect()
    }
    /// A preset only becomes active with exactly one performer in play.
    pub(super) fn feature(&self, board: &[Piece]) -> Band {
        let choice = if self.plan.heart_guest {
            Some(Band::Heartsteel)
        } else {
            self.plan.guest_band.or(self.selectors.band)
        };
        choice
            .filter(|_| board.iter().filter(|p| p.0 == 93).count() == 1)
            .unwrap_or_default()
    }
}
impl Holder {
    pub(super) fn withdraw(&mut self, bag: &mut Vec<u16>) {
        if self.boosts.contract {
            self.boosts.contract = false;
            grant(bag, 149);
        }
        if let Some(i) = self.items.iter().position(|&v| v == 174) {
            self.items.remove(i);
            grant(bag, 174);
        }
    }
}
