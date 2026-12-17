//! Scuttle encounter. Unlocks a reward once per wave, independent of the
//! number of passive targets. Actual panels can be supplied per PvE round.
//! Fallback panels use the existing PvE health budget, not player abilities.
use super::odds::{table, Bundle, Reward};
use crate::{
    combat::Dummy,
    rng::Random,
    rules::{Piece, RULES},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    pub cell: i32,
    pub health: i32,
    #[serde(default)]
    pub armor: i32,
    #[serde(default)]
    pub resist: i32,
}

pub(super) fn validate(encounter: Option<u16>, rows: &[Vec<Panel>]) -> Result<(), &'static str> {
    if rows.len() > 10 || (!rows.is_empty() && encounter != Some(25)) {
        return Err("scuttle panels require encounter 25, up to ten PvE rounds");
    }
    for (i, row) in rows.iter().enumerate() {
        if row.len() > if i >= 6 { 1 } else { 9 } {
            return Err("expected one late scuttle or up to nine early targets");
        }
        for (n, v) in row.iter().enumerate() {
            if !(0..28).contains(&v.cell)
                || !(1..=500000).contains(&v.health)
                || !(0..=1000).contains(&v.armor)
                || !(0..=1000).contains(&v.resist)
                || row[..n].iter().any(|x| x.cell == v.cell)
            {
                return Err("invalid scuttle panel or occupied cell");
            }
        }
    }
    Ok(())
}

pub(crate) fn wave(stage: usize, round: usize, rows: &[Vec<Panel>], base: &[Piece]) -> Vec<Dummy> {
    let index = if stage == 1 { round - 2 } else { stage + 1 };
    if let Some(row) = rows.get(index).filter(|r| !r.is_empty()) {
        return row
            .iter()
            .map(|p| Dummy::scuttle(p.cell, p.health, p.armor, p.resist))
            .collect();
    }
    let scale = if stage == 1 {
        20
    } else {
        30 + 10 * stage as i32
    };
    let hp = |p: &Piece| RULES.units[p.0].hp[p.1 - 1] * scale / 100;
    if stage >= 5 {
        vec![Dummy::scuttle(3, base.iter().map(hp).sum(), 0, 0)]
    } else {
        base.iter()
            .map(|p| Dummy::scuttle(p.2, hp(p), 0, 0))
            .collect()
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Payout {
    pub stage: usize,
    pub round: usize,
    pub hp: i32,
    pub max_hp: i32,
    pub observed_panel: bool,
    pub opened: Vec<u16>,
    pub rewards: Bundle,
}

impl Payout {
    pub(crate) fn resolve(
        stage: usize,
        round: usize,
        hp: i32,
        max_hp: i32,
        observed_panel: bool,
        rng: &mut Random,
    ) -> Self {
        use Reward::*;
        let mut rewards = Bundle::new();
        let mut opened = vec![];
        if stage >= 5 {
            // Silver is the low-value (grey) orb. One large target, no
            // regeneration. Final HP is sufficient even without a ledger.
            for (pct, name) in [(66, "grey_3"), (33, "blue_4")] {
                if hp * 100 <= max_hp * pct {
                    let row = table(name).unwrap().draw(rng).unwrap();
                    opened.push(row.row);
                    for (&r, &n) in &row.bundle {
                        *rewards.entry(r).or_default() += n;
                    }
                }
            }
        }
        if hp == 0 {
            let gold = match (stage, round) {
                (1, 2) => {
                    rewards.insert(Remover, 5);
                    rewards.insert(Component, 1);
                    2
                }
                (1, 3) => 3,
                (1, 4) => 4,
                (2, 7) => 3,
                (3 | 4, 7) => 5,
                _ => 0,
            };
            if gold > 0 {
                rewards.insert(Gold, gold);
            }
            if stage >= 2 {
                *rewards.entry(Remover).or_default() += 1;
            }
            if stage >= 5 {
                rewards.insert(CompletedAnvil, 2);
            }
        }
        Self {
            stage,
            round,
            hp,
            max_hp,
            observed_panel,
            opened,
            rewards,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn late_thresholds_are_inclusive_and_death_loot_is_separate() {
        for (hp, expected) in [(100, 0), (67, 0), (66, 1), (34, 1), (33, 2), (1, 2), (0, 2)] {
            let q = Payout::resolve(5, 7, hp, 100, true, &mut Random::seed(&[19]));
            assert_eq!(q.opened.len(), expected);
            if expected > 0 {
                assert!((146..=150).contains(&q.opened[0]));
            }
            if expected > 1 {
                assert!((157..=160).contains(&q.opened[1]));
            }
            assert_eq!(
                q.rewards.get(&Reward::CompletedAnvil).copied().unwrap_or(0),
                if hp == 0 { 2 } else { 0 }
            );
        }
    }
    #[test]
    fn early_clear_grants_a_single_bundle() {
        let mut r = Random::seed(&[3]);
        for (stage, round, gold) in [
            (1, 2, 2),
            (1, 3, 3),
            (1, 4, 4),
            (2, 7, 3),
            (3, 7, 5),
            (4, 7, 5),
        ] {
            let q = Payout::resolve(stage, round, 0, 1100, false, &mut r);
            assert_eq!(q.rewards[&Reward::Gold], gold);
            assert!(q.opened.is_empty());
            assert!(Payout::resolve(stage, round, 1, 1100, false, &mut r)
                .rewards
                .is_empty());
        }
    }
}
