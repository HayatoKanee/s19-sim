//! Booster distribution for the three stages. A row contains a weight in
//! thousandths and (cost, stars) grants, not guaranteed identities.
pub(crate) struct Pack(pub u16, pub &'static [(i32, usize)]);
const STAGE_2: &[Pack] = &[
    Pack(135, &[(3, 1), (3, 1), (3, 1), (1, 1)]),
    Pack(135, &[(2, 1), (2, 1), (3, 1), (1, 2)]),
    Pack(135, &[(1, 1), (1, 1), (2, 1), (3, 1), (3, 1)]),
    Pack(135, &[(1, 1), (3, 1), (3, 1), (1, 2)]),
    Pack(135, &[(1, 1), (1, 1), (3, 1), (3, 1), (2, 1), (2, 1)]),
    Pack(135, &[(1, 1), (1, 1), (1, 2), (1, 2), (2, 1)]),
    Pack(80, &[(3, 1), (1, 1), (2, 2)]),
    Pack(80, &[(3, 1), (1, 1), (2, 2)]),
    Pack(15, &[(1, 1), (3, 2)]),
    Pack(15, &[(1, 1), (3, 1), (4, 1), (2, 1)]),
];

const STAGE_3: &[Pack] = &[
    Pack(110, &[(2, 1), (4, 1), (4, 1), (2, 2)]),
    Pack(110, &[(3, 1), (3, 1), (4, 1), (2, 2)]),
    Pack(110, &[(4, 1), (1, 2), (1, 2), (1, 2), (1, 2)]),
    Pack(110, &[(1, 1), (1, 1), (3, 1), (3, 1), (4, 1), (4, 1)]),
    Pack(110, &[(2, 1), (4, 1), (4, 1), (1, 2), (1, 2)]),
    Pack(110, &[(3, 1), (3, 1), (4, 1), (2, 2)]),
    Pack(100, &[(3, 1), (4, 1), (1, 3)]),
    Pack(80, &[(1, 1), (2, 1), (4, 1), (3, 2)]),
    Pack(80, &[(3, 1), (4, 1), (3, 2)]),
    Pack(50, &[(2, 1), (2, 1), (4, 1), (4, 1), (4, 1)]),
    Pack(30, &[(3, 1), (3, 1), (3, 1), (4, 1), (5, 1)]),
];

const STAGE_4: &[Pack] = &[
    Pack(120, &[(5, 1), (2, 3)]),
    Pack(120, &[(1, 1), (1, 1), (2, 1), (2, 1), (5, 1), (3, 2)]),
    Pack(120, &[(5, 1), (1, 2), (1, 2), (3, 2)]),
    Pack(120, &[(4, 1), (5, 1), (5, 1), (2, 2)]),
    Pack(120, &[(4, 1), (4, 1), (5, 1), (5, 1), (1, 1), (1, 1)]),
    Pack(120, &[(4, 1), (4, 1), (5, 1), (1, 1), (2, 2)]),
    Pack(120, &[(1, 1), (5, 1), (5, 1), (1, 3)]),
    Pack(40, &[(5, 1), (3, 1), (4, 2)]),
    Pack(40, &[(3, 1), (3, 1), (5, 1), (1, 3)]),
    Pack(40, &[(5, 1), (5, 1), (5, 1), (5, 1)]),
    Pack(30, &[(3, 1), (5, 1), (4, 2)]),
    Pack(10, &[(1, 1), (4, 1), (5, 2)]),
];

pub(crate) fn rows(stage: usize) -> &'static [Pack] {
    match stage {
        2 => STAGE_2,
        3 => STAGE_3,
        4 => STAGE_4,
        _ => &[],
    }
}
pub(crate) fn draw(stage: usize, mut ticket: u16) -> Option<usize> {
    rows(stage).iter().position(|r| {
        if ticket < r.0 {
            return true;
        }
        ticket -= r.0;
        false
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pack_weights_partition_each_stage_and_preserve_star_grants() {
        for stage in 2..=4 {
            let v = rows(stage);
            let mut counts = vec![0; v.len()];
            for t in 0..1000 {
                counts[draw(stage, t).unwrap()] += 1;
            }
            assert!(draw(stage, 1000).is_none());
            for (&n, Pack(w, grants)) in counts.iter().zip(v) {
                assert_eq!(n, *w);
                assert!(grants
                    .iter()
                    .all(|(k, z)| (1..=5).contains(k) && (1..=3).contains(z)));
            }
        }
    }
}
