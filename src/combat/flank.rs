//! Opening jumps are resolved from the deployment snapshot. The destination
//! is reserved before ordinary movement. Frame zero remains the actual board.
use super::*;
use crate::grid::NEIGHBORS;

impl Fight {
    pub(super) fn may_focus(&self, i: usize, j: usize, spell: bool) -> bool {
        let v = &self.units[j];
        if !spell
            && ((self.now < 48 && self.teams[1 - self.side(i)].special.mist == Some(j))
                || (self.model == Model::Calibrated && self.now < 60 && v.key == 39))
        {
            return false;
        }
        // Both sides choose actions against the same pre-cast tick.
        v.study.as_ref().is_none_or(|s| {
            !s.personal.untargetable.contains(&self.now)
                && s.timers
                    .leap
                    .is_none_or(|(launch, landing)| self.now <= launch || self.now > landing)
        })
    }

    pub(super) fn opening_jumps(&mut self, living: &[Vec<usize>; 2], occupied: &mut u64) {
        let mut jumps = Vec::new();
        for &i in living.iter().flatten() {
            if self.units[i].key != 39 {
                continue;
            }
            let from = self.units[i].cell;
            let side = self.side(i);
            let nearest = living[1 - side]
                .iter()
                .copied()
                .filter(|&j| self.may_focus(i, j, false))
                .min_by_key(|&j| {
                    (
                        self.dist(i, j),
                        radius(from, self.units[j].cell),
                        self.units[j].tie,
                    )
                });
            if let Some(j) = nearest {
                jumps.push((self.slot[i], i, j, self.units[j].cell));
            }
        }
        jumps.sort_unstable();
        for (_, i, j, to) in jumps {
            let from = self.units[i].cell;
            // An occupied rear hex falls back to the nearest open flank.
            // Never evict another unit or use the jump to swap positions.
            let dest = NEIGHBORS[to]
                .iter()
                .copied()
                .filter(|&p| p == from || *occupied & (1 << p) == 0)
                .max_by_key(|&p| (radius(from, p), if self.side(i) == 0 { 55 - p } else { p }));
            self.units[i].target = Some(j);
            if let Some(p) = dest {
                *occupied = (*occupied & !(1 << from)) | (1 << p);
                self.units[i].cell = p;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::review_tests::reviewed;

    #[test]
    fn jump_behind_target_keeps_the_opening_frame_and_blocks_only_basics() {
        let mut f = reviewed(&[39, 19], 1, 1);
        // Reverse of the two-row diagonal jump with the landing in the rear.
        f.units[0].cell = 36;
        f.units[1].cell = 29;
        f.units[2].cell = 23;
        assert_eq!(f.units[0].cell, 36);
        f.step();
        assert_eq!(f.units[0].cell, 17);
        assert_eq!(f.units[0].target, Some(2));
        assert!(!f.may_focus(2, 0, false));
        assert!(f.may_focus(2, 0, true));
        assert_eq!(f.units[2].target, Some(1));
        f.now = 59;
        assert!(!f.may_focus(2, 0, false));
        f.now = 60;
        assert!(f.may_focus(2, 0, false));
    }
    #[test]
    fn sweep_hits_a_forward_neighbor_but_not_the_rear_hex() {
        use super::super::review_tests::{amounts, cast};
        let mut f = reviewed(&[39], 1, 3);
        for (u, p) in f.units.iter_mut().zip([31, 24, 23, 38]) {
            u.cell = p;
        }
        cast(&mut f);
        assert_eq!(amounts(&f, 1), [230]);
        assert_eq!(amounts(&f, 2), [90]);
        assert!(amounts(&f, 3).is_empty());
    }

    #[test]
    fn two_jumpers_do_not_land_on_the_same_unit() {
        let mut f = reviewed(&[39, 39], 1, 2);
        for (u, cell) in f.units.iter_mut().zip([36, 37, 23, 17]) {
            u.cell = cell;
        }
        f.step();
        let mut used = 0u64;
        for u in &f.units {
            assert_eq!(used & (1 << u.cell), 0);
            used |= 1 << u.cell;
        }
        assert_eq!(used.count_ones(), 4);
        assert_eq!(f.dist(0, 2), 1);
        assert_eq!(f.dist(1, 2), 1);
    }
}
