//! The archived text specifies distinct champions and a fallback to gold.
//! The ordinary distribution follows the public 90/10 draw model. Sampling
//! uses identities without replacement. Cost ties use the random draw order.
use crate::{
    rng::Random,
    rules::{Piece, RULES},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reward {
    Gold(i32),
    Copy(usize),
}

pub(crate) fn draw(team: &[Piece], rng: &mut Random) -> Reward {
    let mut best = [0usize; 94];
    for p in team {
        best[p.0] = best[p.0].max(p.1);
    }
    let all = best.iter().filter(|&&z| z > 0).count();
    if all == 0 {
        return Reward::Gold(0);
    }
    // If less than three eligible identities remain, use the full pool.
    // The precise three-star exception is disputed between public sources.
    let skip = best.iter().filter(|&&z| (1..3).contains(&z)).count() >= 3;
    let mut pool: Vec<_> = best
        .iter()
        .enumerate()
        .filter_map(|(k, &z)| (z != 0 && (!skip || z < 3)).then_some(k))
        .collect();
    let sample = if all >= 3 && rng.below(10) != 0 { 3 } else { 1 };
    for j in 0..sample {
        let pick = j + rng.below(pool.len() - j);
        pool.swap(j, pick);
    }
    let key = *pool[..sample]
        .iter()
        .min_by_key(|&&k| RULES.units[k].cost)
        .unwrap();
    if all < 3 {
        Reward::Gold(RULES.units[key].cost)
    } else {
        Reward::Copy(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn board(keys: &[usize]) -> Vec<Piece> {
        keys.iter()
            .enumerate()
            .map(|(i, &k)| Piece(k, 1, i as i32, vec![]))
            .collect()
    }
    #[test]
    fn duplicates_do_not_weight_the_pool_and_small_boards_give_gold() {
        let a = board(&[0, 0, 15, 15, 15, 33, 49, 71]);
        let b = board(&[71, 49, 33, 15, 0]);
        let mut r = Random::seed(&[559]);
        let mut s = Random::seed(&[559]);
        for _ in 0..1000 {
            assert_eq!(draw(&a, &mut r), draw(&b, &mut s));
        }
        assert_eq!(draw(&[], &mut r), Reward::Gold(0));
        assert_eq!(draw(&board(&[49, 49, 49]), &mut r), Reward::Gold(4));
        for _ in 0..100 {
            assert!(matches!(
                draw(&board(&[0, 0, 15]), &mut r),
                Reward::Gold(1 | 2)
            ));
        }
        let mut team = board(&[0, 15, 33, 49]);
        team[0].1 = 3;
        for _ in 0..1000 {
            assert_ne!(draw(&team, &mut r), Reward::Copy(0));
        }
    }

    #[test]
    fn cheapest_of_three_plus_uniform_matches_the_analytical_eight_unit_mix() {
        let a = board(&[0, 15, 16, 33, 34, 49, 50, 71]);
        let mut r = Random::seed(&[80]);
        let mut hist = [0; 5];
        const N: i32 = 100_000;
        for _ in 0..N {
            let Reward::Copy(k) = draw(&a, &mut r) else {
                panic!()
            };
            hist[(RULES.units[k].cost - 1) as usize] += 1;
        }
        // 56 unordered triples. Counts by cheapest cost are 21/25/9/1/0.
        for i in 0..5 {
            let p = 0.9 * [21., 25., 9., 1., 0.][i] / 56. + 0.1 * [1., 2., 2., 2., 1.][i] / 8.;
            assert!(
                (f64::from(hist[i]) / f64::from(N) - p).abs() < 0.005,
                "{hist:?}"
            );
        }
    }
}
