//! 19.1C encounter amounts. The encounter itself is selected by the caller.
//! The five published subscription rows share one draw across the lobby.
//! Stage observations may override individual payouts (including zero).
use super::catalog::Tier;
use crate::rng::Random;

// Data-specific encounter constraints independent of card-to-card exclusions.
// Conditional prerequisites remain filtered by Card::eligible.
pub fn allows(encounter: Option<u16>, id: u16) -> bool {
    !match encounter {
        Some(3) => matches!(id, 11 | 27 | 134 | 232 | 244),
        Some(8) => matches!(id, 32 | 33 | 103 | 104 | 114 | 115 | 119 | 161 | 162 | 339),
        Some(10) => {
            matches!(id,12|30|35|56|62|76|83|103..=105|114|115|119|128|155|160..=162|179..=183|201|227|246|250|259|270|273|288|316|339|349)
        }
        Some(19) => id == 122,
        Some(20) => matches!(id, 15 | 51 | 52 | 80 | 98 | 183 | 208 | 236 | 268),
        Some(21) => matches!(
            id,
            15 | 32 | 33 | 51 | 52 | 98 | 103 | 104 | 160..=162 | 208 | 236 | 268
        ),
        Some(23) => matches!(id, 31 | 143 | 172 | 344),
        Some(24) => matches!(id, 45 | 321 | 322),
        Some(25) => matches!(id, 122 | 147 | 149 | 151 | 152 | 154),
        _ => false,
    }
}

pub const GOLD: [[i32; 6]; 5] = [
    [2, 3, 4, 5, 6, 7],
    [4, 6, 8, 10, 12, 14],
    [6, 9, 12, 15, 18, 21],
    [1, 1, 2, 2, 3, 3],
    [16, 24, 32, 40, 48, 56],
];

fn row(draw: usize) -> usize {
    match draw {
        0..=34 => 0,
        35..=59 => 1,
        60..=82 => 2,
        83..=97 => 3,
        _ => 4,
    }
}

pub(super) fn check_gold(
    encounter: Option<u16>,
    observed: &[Option<i32>],
) -> Result<(), &'static str> {
    if observed.len() > 6 || (!observed.is_empty() && encounter != Some(13)) {
        return Err("gold subscription observations require encounter 13, stages 2 through 7");
    }
    for (i, &given) in observed.iter().enumerate() {
        if given.is_some_and(|g| g != 0 && !GOLD.iter().any(|r| r[i] == g)) {
            return Err("unknown gold subscription payout for that stage");
        }
    }
    Ok(())
}

pub(crate) fn gold(seed: i64, observed: &[Option<i32>]) -> [i32; 6] {
    let draw = Random::named(&format!("{seed}/subscription")).below(100);
    let mut schedule = GOLD[row(draw)];
    for (amount, recorded) in schedule.iter_mut().zip(observed) {
        if let Some(v) = recorded {
            *amount = *v;
        }
    }
    schedule
}

pub fn tier(encounter: Option<u16>, stage: usize) -> Option<Tier> {
    if !(2..=4).contains(&stage) {
        return None;
    }
    match (encounter, stage) {
        (Some(1), _) => Some([Tier::Silver, Tier::Gold, Tier::Prismatic][stage - 2]),
        (Some(5), _) | (Some(15), 4) | (Some(17), 2) => Some(Tier::Gold),
        (Some(16 | 22), _) | (Some(12), 4) | (Some(14), 2) => Some(Tier::Prismatic),
        _ => None,
    }
}

/// The five tour families represented in the locked augment list.
pub const TOURS: [usize; 5] = [0, 2, 6, 7, 10];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn subscription_intervals_and_overrides() {
        let mut counts = [0; 5];
        for d in 0..100 {
            counts[row(d)] += 1;
        }
        assert_eq!(counts, [35, 25, 23, 15, 2]);
        assert_eq!(
            GOLD.map(|r| r.into_iter().sum::<i32>()),
            [27, 54, 81, 12, 216]
        );
        let original = gold(44, &[]);
        assert!(GOLD.contains(&original));
        let partial = gold(44, &[None, Some(0), Some(32)]);
        assert_eq!(&partial[1..3], &[0, 32]);
        assert_eq!(partial[0], original[0]);
        assert_eq!(&partial[3..], &original[3..]);
        assert!(check_gold(Some(13), &[None, Some(0), Some(32)]).is_ok());
        assert!(check_gold(Some(13), &[Some(3)]).is_err());
        assert!(check_gold(Some(13), &[None; 7]).is_err());
        assert!(check_gold(None, &[Some(4)]).is_err());
    }
}
