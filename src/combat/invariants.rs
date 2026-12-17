//! Generated deployments exercise every supported tier, including very large
//! 3-star effects. These invariants test engine bookkeeping, not match fidelity.
use super::*;
use crate::rules::RULES;

fn lineup(base: usize, stars: usize) -> Vec<Piece> {
    [0, 5, 8, 13, 15, 18, 24, 27]
        .into_iter()
        .enumerate()
        .map(|(j, cell)| {
            let key = (base + 19 * j) % RULES.units.len();
            let tier = if j == 0 { stars } else { 1 + (base + j) % 3 };
            Piece(key, tier, cell, vec![])
        })
        .collect()
}

fn play(teams: [&[Piece]; 2], seed: u32) -> ResultData {
    play_with(
        teams,
        seed,
        [&[Augment::Espresso, Augment::TonsOfStats][..]; 2],
    )
}
fn play_with(teams: [&[Piece]; 2], seed: u32, augments: [&[Augment]; 2]) -> ResultData {
    let battle = Battle {
        left: teams[0],
        right: teams[1],
        stage: 6,
        perks: [&[], &[]],
        scale: 100,
        loss: 8,
    };
    let items = teams.map(|team| {
        team.iter()
            .enumerate()
            .map(|(i, _)| match i {
                0 => vec![Gear::Deathcap, Gear::Gauntlet, Gear::RadiantShojin],
                1 => vec![Gear::Bramble, Gear::Stoneplate, Gear::Sunfire],
                2 => vec![Gear::RedBuff, Gear::Rageblade],
                4 => vec![Gear::Morello, Gear::Gunblade],
                _ => vec![],
            })
            .collect::<Vec<_>>()
    });
    let inputs = StudyInputs {
        gear: [&items[0], &items[1]],
        augments,
        ..Default::default()
    };
    let mut recorded = Random::seed(&[seed]);
    let mut fast = Random::seed(&[seed]);
    let (res, log) = battle.measure(&mut recorded, Model::Calibrated, inputs);
    let compact = battle.resolve_opening(&mut fast, Model::Calibrated, inputs);
    assert!(compact.frames.is_empty());
    assert_eq!(compact.signed, res.signed);
    assert_eq!(compact.ticks, res.ticks);
    assert_eq!(compact.summary, res.summary);
    assert_eq!(compact.contributions, res.contributions);
    assert_eq!(compact.draw_loss, res.draw_loss);
    assert_eq!(fast.word(), recorded.word());
    assert_eq!(compact.summons.len(), res.summons.len());
    let count = teams[0].len() + teams[1].len() + res.summons.len();
    let mut damage = vec![0i64; count];
    for hit in log.contacts {
        assert!(hit.launched <= hit.tick && hit.tick <= res.ticks);
        assert!(hit.target < count && hit.source < count);
        assert!(hit.displayed >= 0 && hit.absorbed >= 0 && hit.hp_lost >= 0 && hit.overkill >= 0);
        damage[hit.source] += i64::from(hit.hp_lost);
    }
    assert_eq!(res.frames.len(), res.ticks as usize + 1);
    let mut prior = vec![0; count];
    for frame in &res.frames {
        assert_eq!(frame.len(), count);
        let mut taken = 0u64;
        for (i, u) in frame.iter().enumerate() {
            assert!(u.0 < 56 && u.1 >= 0 && u.2 >= prior[i] && u.4 >= 0);
            prior[i] = u.2;
            if u.1 > 0 {
                assert_eq!(taken & (1u64 << u.0), 0, "seed {seed} cell {}", u.0);
                taken |= 1u64 << u.0;
            }
        }
    }
    for (i, &(hp, dealt)) in res.summary.iter().enumerate() {
        assert_eq!(hp, res.frames.last().unwrap()[i].1);
        assert_eq!(dealt, prior[i]);
        // Passive sources are intentionally absent from the contact log.
        assert!(i64::from(dealt) >= damage[i]);
    }
    res
}

#[test]
fn reviewed_roster_keeps_live_hexes_unique_and_damage_accounted_for() {
    let mut s = 0;
    let mut frames = 0;
    for layout in 0..3 {
        for (k, stats) in RULES.units.iter().enumerate() {
            for z in 1..=4 {
                if stats.hp[z - 1] == 0 && !(z == 4 && Model::Calibrated.fourth_sheet(k)) {
                    continue;
                }
                let mut a = lineup(k, z);
                let mut b = lineup(
                    if layout == 0 {
                        (k + 43) % RULES.units.len()
                    } else {
                        k + 43
                    },
                    2,
                );
                if layout == 2 {
                    a.truncate(5);
                    b.truncate(7);
                }
                let seed = s % 315;
                let f = play([&a, &b], seed);
                let g = play([&b, &a], seed);
                assert_eq!(
                    (f.signed, f.ticks),
                    (-g.signed, g.ticks),
                    "key {k} tier {z}"
                );
                let n = a.len() + b.len();
                let other = |i: usize| if i < n { (i + b.len()) % n } else { i };
                for (t, (first, second)) in f.frames.iter().zip(&g.frames).enumerate() {
                    for (i, u) in first.iter().enumerate() {
                        let mut v = second[other(i)].clone();
                        v.0 = 55 - v.0;
                        if v.5 >= 0 && v.5 < n as i32 {
                            v.5 = (v.5 + a.len() as i32) % n as i32;
                        }
                        assert_eq!(*u, v, "key {k} tier {z} tick {t} unit {i}");
                    }
                    frames += 1;
                }
                s += 1;
            }
        }
    }
    assert_eq!(s, 3 * 315);
    eprintln!("checked {s} mirrored battles, {frames} frame pairs");
}

#[test]
fn all_alternate_sheets_keep_mirrored_frames_and_compact_results() {
    use Augment::*;
    for (n, tag) in [
        AxeCrescendo,
        BiteMarks,
        DancinNPrancin,
        HesElectric,
        LifeguardOnDuty,
        PunchLine,
        TibbersICantSeeTheStage,
    ]
    .into_iter()
    .enumerate()
    {
        for z in 1..=4 {
            for seed in 0..4 {
                let k = tag.hero_key().unwrap();
                let mut a = lineup(k, z);
                a[1].0 = 47;
                let b = lineup((n + seed) * 6 + 7, 1 + seed % 3);
                let selected = &[tag, Espresso, TonsOfStatsGold][..];
                let other = &[GlassCannon, PlotArmor][..];
                let mut f = play_with([&a, &b], seed as u32, [selected, other]);
                let mut g = play_with([&b, &a], seed as u32, [other, selected]);
                assert_eq!(
                    (f.signed, f.ticks),
                    (-g.signed, g.ticks),
                    "{tag:?} {z}* seed {seed}"
                );
                let m = a.len() + b.len();
                for (t, (left, right)) in f.frames.iter_mut().zip(&mut g.frames).enumerate() {
                    right[..m].rotate_left(b.len());
                    for (i, (u, v)) in left.iter().zip(right).enumerate() {
                        v.0 = 55 - v.0;
                        if (0..m as i32).contains(&v.5) {
                            v.5 = (v.5 + a.len() as i32) % m as i32;
                        }
                        assert_eq!(u, v, "{tag:?} {z}* seed {seed} tick {t} index {i}");
                    }
                }
            }
        }
    }
}
