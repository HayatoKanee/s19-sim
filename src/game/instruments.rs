//! Manual choices for board instruments. The separate purchasable band
//! uses action 513 and has no influence on these cells.
use super::{seat::Seat, Piece, RULES};
use crate::season::beach::quantity;
pub(super) const PIN: usize = 21100;
pub(super) const CLEAR: usize = PIN + 56;

impl Seat {
    fn available(&self, board: &[Piece]) -> usize {
        let mut mask = 0u128;
        for (p, h) in board.iter().zip(&self.board) {
            if RULES.units[p.0].has(15) || h.items.contains(&56) {
                mask |= 1 << p.0;
                if mask.count_ones() >= 5 {
                    break;
                }
            }
        }
        quantity(mask.count_ones() as usize)
    }
    pub(super) fn instrument_actions(&self, board: &[Piece], ids: &mut Vec<usize>) {
        if self.instrument_cells != [None; 2] {
            ids.push(CLEAR);
        }
        if board.len() < 3 {
            return;
        }
        for slot in 0..self.available(board) {
            for tile in 0..28 {
                if !self.instrument_cells.contains(&Some(tile))
                    && !board.iter().any(|p| p.2 == tile)
                {
                    ids.push(PIN + 28 * slot + tile as usize);
                }
            }
        }
    }
    pub(super) fn instrument_action(&mut self, id: usize) {
        if id == CLEAR {
            self.instrument_cells = [None; 2];
        } else {
            self.instrument_cells[(id - PIN) / 28] = Some(((id - PIN) % 28) as i32);
        }
    }
}
