//! Set 19.1C decibel table. Each row is in tenths of a percent before
//! scaling for four members or a non-member. Keep HP and odds in basis points.
use super::{AugmentHistory, Model};

const POINTS: [[i32; 11]; 4] = [
    [0, 18, 36, 52, 68, 84, 100, 116, 132, 146, 160],
    [0, 35, 70, 102, 134, 162, 190, 215, 240, 260, 280],
    [0, 32, 64, 94, 124, 149, 174, 197, 220, 240, 260],
    [0, 20, 40, 60, 80, 100, 120, 136, 152, 166, 180],
];
#[derive(Default, Clone, Copy)]
pub(crate) struct Mix([i32; 4]);

pub(crate) fn balance(n: usize, mut levels: [u8; 4]) -> [u8; 4] {
    let budget = match n {
        0 | 1 => 0,
        2 => 10,
        3 => 16,
        _ => 18,
    };
    let mut left = budget - levels.iter().map(|&x| i32::from(x)).sum::<i32>();
    for v in &mut levels {
        let current = i32::from(*v);
        let adjustment = left.clamp(-current, 10 - current);
        *v = (current + adjustment) as u8;
        left -= adjustment;
    }
    levels
}
impl Mix {
    pub fn from(model: Model, n: usize, history: Option<&AugmentHistory>) -> Self {
        if model != Model::Calibrated || n < 2 {
            return Self::default();
        }
        let db = balance(n, history.and_then(|h| h.mix).unwrap_or_default());
        Self(std::array::from_fn(|i| {
            POINTS[i][db[i] as usize] * if n >= 4 { 15 } else { 10 }
        }))
    }
    pub fn portion(self, member: bool) -> [i32; 4] {
        if member {
            self.0
        } else {
            self.0.map(|n| n / 2)
        }
    }
}

pub fn payout(stage: usize) -> i32 {
    match stage {
        0..=3 => 1,
        4 | 5 => 2,
        6 => 3,
        7 => 4,
        _ => 6,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unspent_and_lost_levels_use_the_same_stat_priority() {
        assert_eq!(balance(2, [0; 4]), [10, 0, 0, 0]);
        assert_eq!(balance(3, [0; 4]), [10, 6, 0, 0]);
        assert_eq!(balance(2, [2, 3, 3, 8]), [0, 0, 2, 8]);
        assert_eq!(balance(4, [0, 0, 0, 10]), [8, 0, 0, 10]);
        for n in 0..=5 {
            for x in 0..14641 {
                let db = std::array::from_fn(|i| ((x / 11usize.pow(i as u32)) % 11) as u8);
                let y = balance(n, db);
                assert_eq!(y.iter().sum::<u8>(), [0, 0, 10, 16, 18, 18][n]);
                assert!(y.iter().all(|&v| v <= 10));
                assert_eq!(balance(n, y), y);
            }
        }
    }
    #[test]
    fn locked_breakpoints_and_per_kill_gold_match_pre_change_values() {
        let h = AugmentHistory {
            mix: Some([0, 0, 0, 10]),
            ..Default::default()
        };
        assert_eq!(
            Mix::from(Model::Calibrated, 2, Some(&h)).portion(true),
            [0, 0, 0, 1800]
        );
        assert_eq!(
            Mix::from(Model::Calibrated, 4, Some(&h)).portion(false),
            [990, 0, 0, 1350]
        );
        assert_eq!(
            Mix::from(Model::Calibrated, 3, None).portion(true),
            [1600, 1900, 0, 0]
        );
        assert_eq!(
            (1..=9).map(payout).collect::<Vec<_>>(),
            [1, 1, 1, 2, 2, 3, 4, 6, 6]
        );
    }
}
