//! Compare the neutral packets emitted by the calibrated engine against
//! archived totals. The fixture is not linked into a training binary.
use super::{
    hits::{Allocation, Motion},
    review_tests::{cast, reviewed},
    *,
};

const POINT: i64 = 10_000;

fn amount(h: &Hit) -> i64 {
    i64::from(h.raw) * POINT + i64::from(h.remainder)
}
fn scene(key: usize, star: usize, n: usize) -> Fight {
    let mut f = reviewed(&[key], star, n);
    for (i, u) in f.units.iter_mut().enumerate() {
        u.cell = 28 + i;
        u.bonus = 0;
        u.power = 100;
        u.amp = 100;
        u.crit = 0;
        u.encore = 0;
        u.tempo = u.stats().speed;
    }
    f
}

// Use a named probe for each distinct packet group. We sum the emitted
// pre-defense values and never infer damage by subtracting health bars.
fn observe(key: usize, metric: &str, star: usize) -> i64 {
    let target = if matches!(metric, "splash" | "normal") {
        2
    } else {
        1
    };
    if key == 4 {
        let mut f = scene(4, star, 1);
        f.units[0].armor = 0;
        f.ledger.as_mut().unwrap().damage = Some(vec![]);
        f.settle(vec![Hit::new(1, 0, 250, false)]);
        return i64::from(f.ledger.unwrap().damage.unwrap()[0].flat_block) * POINT;
    }
    let mut f = scene(
        key,
        star,
        if key == 64 {
            6
        } else if key == 32 {
            3
        } else {
            target
        },
    );
    let u = &mut f.units[0];
    match (key, metric) {
        (16, "flurry_speed") => {
            cast(&mut f);
            return i64::from(f.units[0].bonus_speed_pct(1)) * POINT;
        }
        (12, _) => {
            u.orbs = 1;
            f.basic(0, 1);
        }
        (16 | 54, _) => {
            cast(&mut f);
            f.basic(0, 1);
        }
        (42 | 55, _) => {
            u.attacks = if key == 42 { 2 } else { 3 };
            f.basic(0, 1);
        }
        (44, "detonation") => {
            u.study.get_or_insert_with(Default::default).personal.marks = 1 << 1;
            cast(&mut f);
        }
        (64, _) => {
            u.cell = 31;
            assert_eq!(crate::grid::NEIGHBORS[31].len(), 6);
            for (actor, &cell) in f.units[1..].iter_mut().zip(&crate::grid::NEIGHBORS[31]) {
                actor.cell = cell;
            }
            cast(&mut f);
        }
        (66, _) => {
            u.casts = 2;
            cast(&mut f);
        }
        (84, _) if star == 3 => {
            // Third star always surfs. Probe the published base volley
            // separately and verify the replacement in a normal cast.
            let base = u.stats().power[star - 1];
            cast(&mut f);
            assert!(f
                .pending
                .iter()
                .flatten()
                .any(|h| h.motion == Motion::Teleport));
            f.pending.iter_mut().for_each(Vec::clear);
            f.volley(0, 1, base, false);
        }
        _ => cast(&mut f),
    }
    let all: Vec<_> = f
        .pending
        .iter()
        .flatten()
        .copied()
        .filter(|h| h.raw > 0)
        .collect();
    let first = all
        .first()
        .unwrap_or_else(|| panic!("empty key {key} / {metric} / {star}"));
    match (key, metric) {
        (12 | 42, _) => all.iter().filter(|h| !h.basic).map(amount).sum(),
        (37, _) => {
            let Allocation::Vortex(shared) = first.allocate else {
                panic!("no delayed pool")
            };
            amount(first) + i64::from(shared) * POINT
        }
        (43, _) => all
            .iter()
            .flat_map(|&wave| f.allocate_at_contact(wave))
            .filter(|h| h.dst == target)
            .map(|h| amount(&h))
            .sum(),
        (55, _) => {
            amount(all.iter().find(|h| h.basic).unwrap()) - i64::from(f.units[0].attack) * POINT
        }
        (59, _) => all
            .iter()
            .filter(|h| h.motion == Motion::Nail)
            .map(amount)
            .sum(),
        (64, _) => {
            assert_eq!(all.len(), 6);
            all.iter().map(amount).sum()
        }
        (67, "combo") => all[..all.len() - 1].iter().map(amount).sum(),
        (77, _) => all[..2].iter().map(amount).sum(),
        (78, "bounce") => {
            let Allocation::Pinball(min, frac, step) = first.allocate else {
                panic!("missing pinball")
            };
            // The initial launch packet is still in the queue in this probe.
            f.pending.iter_mut().for_each(Vec::clear);
            f.pinball(
                *first,
                crate::study::calibrated::Amount::from_parts(min, i32::from(frac)),
                step,
            )
            .unwrap();
            amount(&f.pending[1][0])
        }
        (80, _) => {
            assert!(all.iter().all(|h| h.motion == Motion::Pounce));
            // Requested total before the progressive per-jump multiplier.
            all.len() as i64 * amount(first)
        }
        _ => all.iter().filter(|h| h.dst == target).map(amount).sum(),
    }
}

#[test]
fn neutral_totals_by_star() {
    // Each row contains the first audit index, unit, probe, and hundredths
    // of a point by star. This includes several half and quarter points.
    type Row = (usize, usize, String, Vec<i64>);
    let rows: Vec<Row> =
        serde_json::from_str(include_str!("../../tests/fixtures/amounts-19.1c.json")).unwrap();
    let mut errors = Vec::new();
    let mut count = 0;
    for (id, key, metric, values) in rows {
        assert_eq!(id, count + 1);
        for (idx, cents) in values.into_iter().enumerate() {
            let actual = observe(key, &metric, idx + 1);
            if actual != cents * 100 {
                errors.push((id + idx, key, metric.clone(), idx + 1, actual, cents * 100));
            }
            count += 1;
        }
    }
    assert_eq!(count, 180);
    assert!(errors.is_empty(), "{errors:?}");
}
