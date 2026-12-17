//! Per-holder augment effects. Permanent grants follow the piece through a
//! merge. An opening-only recommendation never enters the player's inventory.
use super::{seat::Seat, Piece, Player, RULES};
use crate::{
    combat::{Gear, Model},
    season::{
        armory::recommended,
        items::{grant, item},
    },
    study::{benefits::cooking_target, lineup::membership},
};

impl Seat {
    pub(super) fn run_wild(&mut self, board: &[Piece], gear: &mut [Vec<Gear>]) -> Vec<i32> {
        if !self.account.cards().contains(&113) {
            return Vec::new();
        }
        let band = self.feature(board);
        let mut eligible = (0..board.len())
            .filter(|&i| {
                let k = board[i].0;
                self.board[i].items.len().max(gear[i].len()) < 3
                    && (band.bits(k) | membership(k, &gear[i], Model::Calibrated)) & (1 << 10) != 0
            })
            .collect::<Vec<_>>();
        // Observed openings supply the actual recipients. For a season,
        // the order on ties is provisional, just like the role-based pool.
        eligible.sort_unstable_by_key(|&i| {
            let p = &board[i];
            (
                std::cmp::Reverse((p.1, self.board[i].items.len(), RULES.units[p.0].cost)),
                p.2,
            )
        });
        let mut recipients = Vec::new();
        for i in eligible.into_iter().take(2) {
            let options = recommended(board[i].0)
                .iter()
                .filter_map(|&id| item(id)?.gear)
                .filter(|g| gear[i].iter().all(|w| !g.conflicts(*w)))
                .collect::<Vec<_>>();
            if !options.is_empty() {
                gear[i].push(options[self.items.below(options.len())]);
                recipients.push(board[i].2);
            }
        }
        recipients
    }
}

impl Player {
    /// Use the formation at the start of planning, before moves, new
    /// equipment or newly selected augments. One grant per carrying ally.
    pub(super) fn cooking_round(&mut self) {
        let c = self.career.as_mut().unwrap();
        if !c.account.cards().contains(&119) {
            return;
        }
        for i in 0..c.board.len() {
            if c.board[i]
                .items
                .iter()
                .any(|id| matches!(id, 9..=13 | 50..=65))
            {
                if let Some(k) = cooking_target(&self.board, i) {
                    c.board[k].cooking_grants += 1;
                }
            }
        }
    }
    pub(super) fn slot_cost(&self, deployed: bool, index: usize) -> usize {
        let Some(c) = &self.career else { return 1 };
        let (team, holders) = if deployed {
            (&self.board, &c.board)
        } else {
            (&self.bench, &c.bench)
        };
        1 + usize::from(team[index].0 == 90)
            + usize::from(c.account.cards().contains(&117) && holders[index].items.contains(&76))
    }
    pub(super) fn squad_used(&self) -> usize {
        (0..self.board.len()).map(|i| self.slot_cost(true, i)).sum()
    }
    // Picking a card or reforging a prior artifact may change the slot cost
    // after deployment. Return only the excess mail, without selling units.
    pub(super) fn free_excess_mail(&mut self) {
        let mut excess = self.squad_used().saturating_sub(self.squad_limit());
        if excess == 0 {
            return;
        }
        let c = self.career.as_mut().unwrap();
        if !c.account.cards().contains(&117) {
            return;
        }
        for h in c.board.iter_mut().rev() {
            if h.items.contains(&76) {
                h.items.retain(|&id| {
                    if id == 76 {
                        grant(&mut c.bag, id);
                        false
                    } else {
                        true
                    }
                });
                excess -= 1;
                if excess == 0 {
                    break;
                }
            }
        }
    }
}
