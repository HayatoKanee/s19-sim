//! Read-only alternatives for grouped combat text. A pair of fractional
//! projectiles can display one more point together than individually.
//! Neither value here is substituted into combat, forecast or assessment.
use s19sim::combat::{DamageRecord, Trigger};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, Debug)]
pub(super) struct Group {
    /// Zero-based indices into the unchanged packet ledger.
    indices: Vec<usize>,
    sum_of_displays: i64,
    display_if_grouped: i64,
}

/// Keep an exact rational for packets with the same effective resistance.
/// No group crosses a source, target, launch, contact tick or damage school.
fn ratio(h: &DamageRecord) -> (i128, i128) {
    let resistance = i128::from(h.resistance.max(0))
        * i128::from(100 - h.reduction_pct)
        * i128::from(100 - h.penetration_pct);
    let scale =
        i128::from(100 - h.durability_pct) * 10_000 - i128::from(h.trait_bonus_fraction_1e4);
    let top = i128::from(h.before_defense) * 1_000_000 + i128::from(h.before_defense_fraction_1e6);
    let den = (1_000_000 + resistance) * 1_000_000;
    ((top * scale - i128::from(h.flat_block) * den).max(den), den)
}
pub(super) fn groups(hits: &[DamageRecord]) -> Vec<Group> {
    let mut map = BTreeMap::new();
    for (index, h) in hits.iter().enumerate() {
        let c = h.contact;
        if c.trigger != Trigger::Cast {
            continue;
        }
        let (n, d) = ratio(h);
        let key = (c.source, c.target, c.launched, c.tick, h.school as u8, d);
        let (indices, sum, top) = map.entry(key).or_insert_with(|| (Vec::new(), 0i64, 0i128));
        indices.push(index);
        *sum += i64::from(c.displayed);
        *top += n;
    }
    let mut joined = map
        .into_iter()
        .filter_map(|((_, _, _, _, _, d), (indices, sum, top))| {
            (indices.len() > 1).then_some(Group {
                indices,
                sum_of_displays: sum,
                display_if_grouped: (top / d) as i64,
            })
        })
        .collect::<Vec<_>>();
    joined.sort_by_key(|g| g.indices[0]);
    joined
}

#[cfg(test)]
mod tests {
    use super::*;
    use s19sim::{
        combat::{Battle, Gear, Model, StudyInputs},
        rng::Random,
        rules::Piece,
    };
    #[test]
    fn followups_retain_fractional_amounts_until_the_last_step() {
        let board = Battle {
            left: &[
                Piece(23, 1, 3, vec![]),
                Piece(7, 1, 2, vec![]),
                Piece(40, 1, 0, vec![]),
                Piece(43, 1, 1, vec![]),
                Piece(9, 1, 5, vec![]),
            ],
            right: &[Piece(4, 1, 4, vec![]), Piece(21, 1, 24, vec![])],
            stage: 2,
            scale: 100,
            loss: 2,
            perks: [&[], &[]],
        };
        let (_, hits) = board.explain_damage(
            &mut Random::seed(&[0]),
            Model::Calibrated,
            StudyInputs {
                gear: [
                    &[
                        vec![Gear::Sword, Gear::Shojin],
                        vec![],
                        vec![],
                        vec![],
                        vec![],
                    ],
                    &[vec![Gear::Belt], vec![]],
                ],
                ..Default::default()
            },
        );
        let joined = groups(&hits);
        let original = joined
            .iter()
            .find(|g| {
                let c = hits[g.indices[0]].contact;
                c.source == 0 && c.target == 5
            })
            .unwrap();
        assert_eq!(
            (original.sum_of_displays, original.display_if_grouped),
            (88, 89)
        );
        assert_eq!(original.indices.len(), 2);
    }
}
