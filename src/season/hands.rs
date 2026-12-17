//! Payout rules for the shop visible at the start of player combat.
//! The order of the five slots matters only for three consecutive sevens.
use crate::{rng::Random, rules::RULES};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Hand {
    Small,
    Three,
    Four,
    Five,
    Jokers,
    Perfect(usize),
    Partner,
    FourSwords,
    Sevens,
    Royal,
    Fire,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Prize {
    Gold(i32),
    Cost(i32),
    FourAndThree,
    Component,
    PairAndAnvil,
    CompletedAnvil,
    Chest,
    OneOfEach,
    FiveAndGold,
    FourStar,
    ChampionAndItem(usize),
    Partner,
    Swords,
    Crown,
    Hatchet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Result {
    pub hand: Hand,
    pub prize: Prize,
}

fn classify(shop: &[Option<usize>; 5]) -> Option<Hand> {
    // Special hands replace ordinary ones. Check identity before cost.
    if let Some(k) = shop[0] {
        if shop.iter().all(|&v| v == Some(k)) {
            return Some(if k == 86 {
                Hand::Jokers
            } else {
                Hand::Perfect(k)
            });
        }
    }
    let mut counts = [0u8; 8];
    let mut present = 0u128;
    let mut graves = 0;
    let mut jhin = 0;
    let mut streak = 0;
    let mut sevens = false;
    for slot in shop {
        let Some(k) = *slot else {
            streak = 0;
            continue;
        };
        let cost = RULES.units[k].cost as usize;
        counts[cost] += 1;
        present |= 1 << k;
        graves += usize::from(k == 54);
        jhin += usize::from(k == 55);
        streak = if cost == 7 { streak + 1 } else { 0 };
        sevens |= streak >= 3;
    }
    let has = |&k: &usize| present & (1u128 << k) != 0;
    Some(if graves >= 4 {
        Hand::Partner
    } else if jhin == 4 {
        Hand::FourSwords
    } else if sevens {
        Hand::Sevens
    } else if [0, 16, 27, 45, 48, 60, 64, 90]
        .into_iter()
        .filter(has)
        .count()
        == 5
    {
        Hand::Royal
    } else if [39, 42, 49, 71].iter().all(has) {
        Hand::Fire
    } else {
        match counts.into_iter().max().unwrap() {
            0 => return None,
            1 | 2 => Hand::Small,
            3 => Hand::Three,
            4 => Hand::Four,
            5 => Hand::Five,
            _ => unreachable!(),
        }
    })
}

pub(crate) fn resolve(
    shop: &[Option<usize>; 5],
    stars: usize,
    previous_five: bool,
    rng: &mut Random,
) -> Option<Result> {
    let hand = classify(shop)?;
    let prize = match hand {
        Hand::Small => Prize::Gold(if stars >= 3 { 100 } else { 1 }),
        Hand::Three => Prize::Cost(match rng.below(100) {
            0..=74 => 3,
            75..=94 => 4,
            _ => 5,
        }),
        // Mid-patch 19.1C supersedes the original four-of-a-kind table.
        Hand::Four => [Prize::FourAndThree, Prize::Gold(6), Prize::Component][rng.below(3)],
        Hand::Five if !previous_five => {
            [Prize::PairAndAnvil, Prize::CompletedAnvil, Prize::Chest][rng.below(3)]
        }
        Hand::Five => [Prize::OneOfEach, Prize::Gold(12), Prize::FiveAndGold][rng.below(3)],
        Hand::Jokers => Prize::FourStar,
        Hand::Perfect(k) => Prize::ChampionAndItem(k),
        Hand::Partner => Prize::Partner,
        Hand::FourSwords => Prize::Swords,
        Hand::Sevens => Prize::Gold(40),
        Hand::Royal => Prize::Crown,
        Hand::Fire => Prize::Hatchet,
    };
    Some(Result { hand, prize })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn special_hands_take_priority_and_keep_empty_slots() {
        let cases = [
            ([86; 5], Hand::Jokers),
            ([54; 5], Hand::Perfect(54)),
            ([55; 5], Hand::Perfect(55)),
            ([93; 5], Hand::Perfect(93)),
            ([54, 54, 55, 54, 54], Hand::Partner),
            ([55, 55, 54, 55, 55], Hand::FourSwords),
            ([0, 90, 93, 93, 0], Hand::Sevens),
            ([90, 90, 0, 93, 0], Hand::Three),
            ([0, 27, 60, 90, 45], Hand::Royal),
            ([0, 27, 60, 90, 27], Hand::Small),
            ([71, 39, 42, 49, 49], Hand::Fire),
            ([72, 39, 42, 49, 49], Hand::Small),
            ([0, 0, 3, 7, 8], Hand::Five),
            ([0, 3, 5, 6, 16], Hand::Four),
        ];
        for (line, hand) in cases {
            assert_eq!(classify(&line.map(Some)), Some(hand));
        }
        assert_eq!(classify(&[None; 5]), None);
        assert_eq!(
            classify(&[Some(93), None, Some(91), Some(90), None]),
            Some(Hand::Three)
        );
    }

    #[test]
    fn tiers_and_first_only_rewards_have_separate_distributions() {
        let mut rng = Random::seed(&[86]);
        let rows = [
            (
                [0, 1, 2, 16, 33],
                false,
                [Prize::Cost(3), Prize::Cost(4), Prize::Cost(5)],
                [75000, 20000, 5000],
            ),
            (
                [0, 1, 2, 3, 33],
                false,
                [Prize::FourAndThree, Prize::Gold(6), Prize::Component],
                [33333; 3],
            ),
            (
                [0, 1, 2, 3, 4],
                false,
                [Prize::PairAndAnvil, Prize::CompletedAnvil, Prize::Chest],
                [33333; 3],
            ),
            (
                [0, 1, 2, 3, 4],
                true,
                [Prize::OneOfEach, Prize::Gold(12), Prize::FiveAndGold],
                [33333; 3],
            ),
        ];
        for (keys, next, outcomes, target) in rows {
            let mut seen = [0i32; 3];
            for _ in 0..100_000 {
                let p = resolve(&keys.map(Some), 1, next, &mut rng).unwrap().prize;
                seen[outcomes.iter().position(|x| *x == p).unwrap()] += 1;
            }
            for (count, wanted) in seen.into_iter().zip(target) {
                assert!((count - wanted).abs() < 650, "{count}, {wanted}");
            }
        }
    }
}
