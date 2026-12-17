//! Placement at the planning boundary. Explicit instrument choices take
//! precedence over automatic placement whenever their tiles are still free.
use crate::{
    combat::{Gear, InstrumentCoverage, Model},
    grid::DIST,
    rules::{Piece, RULES},
    study::lineup::grouped,
};

#[derive(Default)]
pub(crate) struct Placement {
    pub cells: [Option<i32>; 2],
    pub cover: InstrumentCoverage,
}
pub(crate) fn quantity(n: usize) -> usize {
    usize::from(n >= 3) + usize::from(n >= 5)
}
pub(crate) fn placement(board: &[Piece], gear: &[Vec<Gear>], pins: [Option<i32>; 2]) -> Placement {
    let slots = quantity(grouped(board, gear, Model::Calibrated)[15]);
    if slots == 0 {
        return Placement::default();
    }
    let occupied = board.iter().fold(0u32, |m, p| m | (1 << p.2));
    let mut fixed = [None; 2];
    for i in 0..slots {
        fixed[i] = pins[i].filter(|&tile| occupied & (1 << tile) == 0);
    }
    let mut seats = fixed;
    let mut free = (!occupied) & ((1 << 28) - 1);
    for &tile in fixed.iter().flatten() {
        free &= !(1u32 << tile);
    }
    let reachable = std::array::from_fn::<_, 28, _>(|cell| {
        board
            .iter()
            .filter(|p| DIST[28 + cell][28 + p.2 as usize] == 1)
            .fold(0u32, |m, p| m | (1 << p.2))
    });
    let anchor = fixed
        .iter()
        .flatten()
        .fold(0u32, |m, &cell| m | reachable[cell as usize]);
    let mut mask = anchor;
    let mut empty = (0..slots).filter(|&i| fixed[i].is_none());
    if let Some(i) = empty.next() {
        let second = empty.next();
        let paired = second.is_some() && free.count_ones() >= 2;
        let mut best = None;
        while free != 0 {
            let a = free.trailing_zeros() as usize;
            free &= free - 1;
            let on_a = anchor | reachable[a];
            if !paired {
                if best.is_none() || on_a.count_ones() > mask.count_ones() {
                    mask = on_a;
                    best = Some((a, None));
                }
                continue;
            }
            let mut candidates = free;
            while candidates != 0 {
                let b = candidates.trailing_zeros() as usize;
                candidates &= candidates - 1;
                let cover = on_a | reachable[b];
                if best.is_none() || cover.count_ones() > mask.count_ones() {
                    mask = cover;
                    best = Some((a, Some(b)));
                }
            }
        }
        if let Some((a, b)) = best {
            seats[i] = Some(a as i32);
            if let Some(j) = second {
                seats[j] = b.map(|tile| tile as i32);
            }
        }
    }
    Placement {
        cells: seats,
        cover: InstrumentCoverage::from_mask(mask),
    }
}

pub fn instruments(board: &[Piece]) -> InstrumentCoverage {
    instruments_with_gear(board, &[])
}
pub fn instruments_with_gear(board: &[Piece], gear: &[Vec<Gear>]) -> InstrumentCoverage {
    placement(board, gear, [None; 2]).cover
}
pub fn all_tiers(board: &[Piece], cover: InstrumentCoverage) -> bool {
    let mut tiers = 0u8;
    for u in board {
        let cost = RULES.units[u.0].cost;
        if (1..=5).contains(&cost) && cover.includes(u.2) {
            tiers |= 1 << (cost - 1);
        }
    }
    tiers == 31
}
