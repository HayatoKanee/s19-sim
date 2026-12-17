//! Separate conditional tables for the 19.1C season experiment.
//! Keep the rounded archival weights (odds.data) intact, including their
//! original totals. See docs/season-19.1c.md for sources and assumptions.
use super::{
    catalog::Tier,
    encounters,
    lobby::Config,
    odds::{table, Entry},
};
use crate::rng::Random;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sampling {
    /// Only recorded encounters and tiers, retain the standalone loot experiment.
    #[default]
    Recorded,
    /// Roll the missing choices from the cross-checked seasonal tables.
    Tables,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Draw {
    pub encounter: u16,
    pub augment_row: u16,
    pub tiers: [Tier; 3],
    /// Bit 0 denotes stage 1. Never sent to a policy's observation.
    pub high_stages: u8,
}

// Relative ticket counts reproduce the published per-row percentages to
// two decimal places. These are estimates of the hidden integer weights.
pub const ENCOUNTERS: [u16; 25] = [
    8, 5, 8, 5, 8, 5, 8, 4, 6, 4, 6, 4, 6, 4, 6, 4, 6, 4, 6, 3, 6, 3, 6, 2, 6,
];
pub const PATTERNS: [u16; 18] = [5, 5, 12, 5, 1, 18, 2, 22, 12, 6, 10, 1, 4, 1, 2, 1, 1, 1];
// 82% × standard table and 18% × premium table. Unit = 0.1%.
pub const BEAT: [u16; 16] = [
    164, 82, 54, 18, 123, 82, 27, 9, 123, 82, 27, 9, 82, 82, 27, 9,
];
pub const HIGH_COUNTS: [u16; 5] = [630, 300, 58, 10, 2];

// The keys below are stable row IDs in odds.data. Repeated bundles, including
// their actual orb contents, are intentionally not copied into this module.
type Choice = (u16, u16);
pub const NORMAL: [&[Choice]; 4] = [
    &[(72, 36), (74, 36), (76, 14), (78, 14)],
    &[
        (109, 20),
        (107, 20),
        (105, 20),
        (113, 15),
        (111, 15),
        (110, 5),
        (112, 5),
    ],
    &[
        (81, 20),
        (85, 20),
        (83, 20),
        (87, 15),
        (89, 15),
        (88, 5),
        (91, 5),
    ],
    &[
        (95, 20),
        (97, 20),
        (93, 20),
        (99, 15),
        (101, 15),
        (98, 5),
        (103, 5),
    ],
];
pub const HIGH: [&[Choice]; 4] = [
    &[(80, 25), (73, 25), (75, 20), (77, 20), (79, 10)],
    &[(106, 44), (108, 44), (114, 12)],
    &[(84, 31), (82, 29), (86, 25), (90, 13), (92, 2)],
    &[(96, 32), (94, 30), (100, 27), (102, 8), (104, 3)],
];

fn interval(mut ticket: usize, entries: &[Choice]) -> Option<u16> {
    for &(id, weight) in entries {
        if ticket < usize::from(weight) {
            return Some(id);
        }
        ticket -= usize::from(weight);
    }
    None
}
fn choose(entries: &[Choice], rng: &mut Random) -> Option<u16> {
    let total = entries.iter().map(|e| usize::from(e.1)).sum();
    if total == 0 {
        return None;
    }
    interval(rng.below(total), entries)
}

fn sequence(entry: &Entry) -> [Tier; 3] {
    let letters = entry.outcome.as_bytes();
    std::array::from_fn(|i| match letters[i] {
        b's' => Tier::Silver,
        b'g' => Tier::Gold,
        b'p' => Tier::Prismatic,
        _ => unreachable!("unknown tier in static table"),
    })
}

fn agrees(seq: [Tier; 3], cfg: &Config, encounter: u16) -> bool {
    cfg.tiers.is_none_or(|t| t == seq)
        && (0..3).all(|i| encounters::tier(Some(encounter), i + 2).is_none_or(|t| seq[i] == t))
        && cfg.seats.iter().all(|p| p.agrees(seq.map(Some)))
}

fn count_tickets(mask: u8) -> u16 {
    // Scale by 12 so a uniformly selected subset per count has integral
    // weights even after conditioning on a partial recording.
    let n = mask.count_ones() as usize;
    HIGH_COUNTS[n] * 12 / [1, 4, 6, 4, 1][n]
}
fn high_stages(recorded: &[Option<u16>], rng: &mut Random) -> Result<u8, &'static str> {
    let mut options = [(0, 0); 16];
    for mask in 0u8..16 {
        if recorded
            .iter()
            .enumerate()
            .all(|(n, id)| id.is_none_or(|k| stage_table(n, mask).iter().any(|e| e.0 == k)))
        {
            options[mask as usize] = (u16::from(mask), count_tickets(mask));
        }
    }
    choose(&options, rng)
        .map(|m| m as u8)
        .ok_or("invalid recorded loot row for stage")
}

fn stage_table(n: usize, mask: u8) -> &'static [Choice] {
    if mask & (1 << n) == 0 {
        NORMAL[n]
    } else {
        HIGH[n]
    }
}
pub fn loot_row(stage: usize, mask: u8, rng: &mut Random) -> Option<u16> {
    if !(1..=4).contains(&stage) {
        return None;
    }
    choose(stage_table(stage - 1, mask), rng)
}
/// Resolve the private lobby copy only, after conditioning the high-stage
/// mask on the original observations. Each stage has its own stream so
/// pinning one row cannot consume a draw from another stage or a seat.
pub(crate) fn resolve_loot_rows(
    rows: &mut Vec<Option<u16>>,
    seed: i64,
    draw: Option<&Draw>,
) -> Result<(), &'static str> {
    rows.resize(4, None);
    for (index, row) in rows.iter_mut().enumerate() {
        let stage = index + 1;
        if row.is_some() || (draw.is_none() && stage > 2) {
            continue;
        }
        let mut rng = Random::named(&format!("{seed}/season/tables/loot/{stage}"));
        *row = Some(match draw {
            Some(d) => loot_row(stage, d.high_stages, &mut rng).ok_or("missing loot table")?,
            None => table(&format!("loot_{stage}"))?.draw(&mut rng)?.row,
        });
    }
    Ok(())
}

pub fn beat_row(rng: &mut Random) -> u16 {
    let weights: [Choice; 16] = std::array::from_fn(|i| (56 + i as u16, BEAT[i]));
    choose(&weights, rng).unwrap()
}

pub(super) fn draw(cfg: &Config, seed: i64) -> Result<Draw, &'static str> {
    let patterns = &table("augments")?.entries;
    let mut events = [(0, 0); 25];
    for (i, slot) in events.iter_mut().enumerate() {
        let id = i as u16 + 1;
        if cfg.encounter.is_some_and(|k| k != id)
            || !patterns.iter().any(|e| agrees(sequence(e), cfg, id))
            || cfg.seats.iter().any(|p| {
                p.picks
                    .iter()
                    .flatten()
                    .chain(p.extra().iter())
                    .any(|&a| !encounters::allows(Some(id), a))
            })
        {
            continue;
        }
        *slot = (id, ENCOUNTERS[i]);
    }
    let stream = |name: &str| Random::named(&format!("{seed}/season/tables/{name}"));
    let encounter = choose(&events, &mut stream("encounter"))
        .ok_or("no encounter and tier pattern satisfy the recorded choices")?;
    let weights: [Choice; 18] = std::array::from_fn(|i| {
        let e = &patterns[i];
        (
            e.row,
            if agrees(sequence(e), cfg, encounter) {
                PATTERNS[i]
            } else {
                0
            },
        )
    });
    let augment_row =
        choose(&weights, &mut stream("tiers")).ok_or("no matching augment pattern")?;
    let tiers = sequence(table("augments")?.observed(augment_row)?);
    let high_stages = high_stages(&cfg.loot_rows, &mut stream("high"))?;
    Ok(Draw {
        encounter,
        augment_row,
        tiers,
        high_stages,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::season::{
        lobby::{Offers, Plan},
        odds::Reward,
    };

    fn check(weights: &[Choice], total: usize) {
        let mut counts = std::collections::BTreeMap::new();
        for t in 0..total {
            *counts.entry(interval(t, weights).unwrap()).or_insert(0u16) += 1;
        }
        assert_eq!(counts.len(), weights.len());
        for &(id, n) in weights {
            assert_eq!(counts[&id], n);
        }
        assert_eq!(interval(total, weights), None);
    }

    #[test]
    fn each_ticket_in_each_table_has_a_unique_destination() {
        for (first, weights, total) in [
            (1, &ENCOUNTERS[..], 133),
            (38, &PATTERNS[..], 109),
            (56, &BEAT[..], 1000),
        ] {
            let entries: Vec<_> = weights
                .iter()
                .enumerate()
                .map(|(n, &w)| (first + n as u16, w))
                .collect();
            check(&entries, total);
        }
        let mut ids = vec![];
        for i in 0..4 {
            let table = table(&format!("loot_{}", i + 1)).unwrap();
            for entries in [NORMAL[i], HIGH[i]] {
                check(entries, 100);
                for &(id, _) in entries {
                    assert!(table.observed(id).is_ok());
                    ids.push(id);
                }
            }
        }
        ids.sort_unstable();
        assert_eq!(ids, (72..=114).collect::<Vec<u16>>());
        let t = table("beat_drop").unwrap();
        let premium = [58, 59, 62, 63, 66, 67, 70, 71];
        assert_eq!(
            t.entries
                .iter()
                .filter(|e| premium.contains(&e.row))
                .map(|e| BEAT[(e.row - 56) as usize])
                .sum::<u16>(),
            180
        );
        assert_eq!(t.observed(59).unwrap().bundle[&Reward::Tier5], 3);
        assert_eq!(t.observed(65).unwrap().bundle[&Reward::Tier4], 4);
        assert_eq!(t.observed(56).unwrap().bundle[&Reward::Gold], 25);
        assert_eq!(t.observed(58).unwrap().bundle[&Reward::Gold], 40);
        let tiers = &table("augments").unwrap().entries;
        let totals = [Tier::Silver, Tier::Gold, Tier::Prismatic].map(|t| {
            tiers
                .iter()
                .enumerate()
                .filter(|(_, a)| sequence(a)[0] == t)
                .map(|(i, _)| PATTERNS[i])
                .sum::<u16>()
        });
        assert_eq!(totals, [28, 71, 10]);
        assert_eq!(sequence(&tiers[7]), [Tier::Gold; 3]);
    }

    #[test]
    fn stage_count_is_shared_conditional_and_not_four_independent_rolls() {
        let mut buckets = [0u16; 5];
        let mut stages = [0u16; 4];
        for mask in 0u8..16 {
            buckets[mask.count_ones() as usize] += count_tickets(mask);
            for (j, m) in stages.iter_mut().enumerate() {
                if mask & (1 << j) != 0 {
                    *m += count_tickets(mask);
                }
            }
        }
        assert_eq!(buckets, HIGH_COUNTS.map(|w| 12 * w));
        assert_eq!(stages, [1362; 4]); // 11.35% each
        let mut rng = Random::seed(&[1]);
        let recorded = [Some(74), Some(114), Some(86), Some(93)];
        assert_eq!(high_stages(&recorded, &mut rng), Ok(0b0110));
        assert!(high_stages(&[Some(114)], &mut rng).is_err());
        assert_eq!(loot_row(5, 15, &mut rng), None);
    }

    #[test]
    fn sampled_events_filter_offers_and_rerolls_and_preserve_recorded_choices() {
        assert_eq!(Config::default().draw(19).unwrap(), None);
        let mut cfg = Config {
            encounter: Some(23),
            seats: vec![Plan {
                picks: [Some(143), None, None],
                ..Plan::default()
            }],
            ..Config::tables()
        };
        assert!(cfg.draw(19).is_err());
        cfg.seats[0].picks = [Some(27), None, None];
        let draw = cfg.draw(19).unwrap().unwrap();
        assert_eq!((draw.tiers[0], draw.encounter), (Tier::Silver, 23));
        assert_eq!(cfg.draw(19).unwrap().unwrap(), draw);
        cfg.seats.clear();
        cfg.encounter = Some(1);
        let draw = cfg.draw(19).unwrap().unwrap();
        assert_eq!(draw.tiers, [Tier::Silver, Tier::Gold, Tier::Prismatic]);
        assert_eq!(draw.augment_row, 41);
        for event in 1..=25 {
            let mut stream = Random::seed(&[event as u32]);
            for tier in [Tier::Silver, Tier::Gold, Tier::Prismatic] {
                for stage in 2..=4 {
                    let mut offers = Offers::for_encounter(
                        stage,
                        None,
                        Some(tier),
                        &[],
                        Some(event),
                        &mut stream,
                    );
                    for slot in 0..3 {
                        while offers.replaceable(slot) {
                            offers.replace(slot).unwrap();
                        }
                        for &id in &offers.visible {
                            assert!(encounters::allows(Some(event), id));
                        }
                    }
                }
            }
        }
    }
}
