//! Carousel category odds are separate from the number of visible slots.
//! No distribution over 9/11/13 is inferred from a few observed counts.
use super::{
    items::{Category, ITEMS},
    odds::table,
};
use crate::rng::Random;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Carousel {
    pub stage: usize,
    pub row: u16,
    pub items: Vec<u16>,
}
pub fn valid_size(stage: usize, n: usize) -> bool {
    matches!((stage, n), (2..=4, 9 | 11 | 13) | (5..=8, 9 | 13))
}
pub fn carousel(
    stage: usize,
    n: usize,
    observed: Option<u16>,
    rng: &mut Random,
) -> Result<Carousel, &'static str> {
    if !valid_size(stage, n) {
        return Err("unsupported stage or slot count for carousel");
    }
    let source = table(match stage {
        2..=4 => "carousel_2_4",
        5 => "carousel_5",
        _ => "carousel_6",
    })?;
    let row = match observed {
        Some(r) => source.observed(r)?,
        None => source.draw(rng)?,
    }
    .row;
    let mut items = vec![];
    let mut components: Vec<u16> = (1..=8).collect();
    rng.shuffle(&mut components);
    match row {
        26..=28 => {
            let special = match row {
                26 => 0,
                27 => 1,
                _ => 3,
            };
            if row != 28 {
                items.extend(1..=8);
            }
            if row == 26 {
                if n >= 11 {
                    items.extend([6, 1]);
                }
                if n >= 13 {
                    items.extend([5, 4]);
                }
            }
            while items.len() < n - special {
                items.push(1 + rng.below(8) as u16);
            }
            for _ in 0..special {
                items.push(9 + rng.below(2) as u16);
            }
        }
        33 => {
            for j in 0..n {
                items.push(11 + (j % 3) as u16);
            }
        }
        29..=32 | 34..=37 => {
            let emblems = match row {
                30 => 1,
                31 | 36 => 2,
                32 | 37 => 3,
                _ => 0,
            };
            if row == 34 {
                items.extend(components.iter().take(if n == 9 { 4 } else { 6 }));
            }
            let mut pool = ITEMS
                .iter()
                .filter(|g| g.kind == Category::Emblem && (row != 30 || g.recipe.is_some()))
                .map(|g| g.id)
                .collect::<Vec<_>>();
            for _ in 0..emblems {
                items.push(pool.swap_remove(rng.below(pool.len())));
            }
            while items.len() < n {
                items.push(14 + rng.below(36) as u16);
            }
        }
        _ => return Err("unexpected carousel row"),
    }
    rng.shuffle(&mut items);
    Ok(Carousel { stage, row, items })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn observed_category_and_slot_count_are_independent() {
        let mut r = Random::seed(&[41]);
        for (stage, rows) in [(2, 26..=28), (4, 26..=28), (5, 29..=33), (6, 34..=37)] {
            for row in rows {
                for n in [9, 11, 13] {
                    let a = carousel(stage, n, Some(row), &mut r);
                    if stage > 4 && n == 11 {
                        assert!(a.is_err());
                        continue;
                    }
                    let a = a.unwrap();
                    assert_eq!(a.items.len(), n);
                    if row == 26 || row == 27 {
                        assert!((1..=8).all(|id| a.items.contains(&id)));
                    }
                    if row == 34 {
                        assert_eq!(
                            a.items.iter().filter(|&&id| id <= 8).count(),
                            if n == 9 { 4 } else { 6 }
                        );
                    }
                    if row == 33 {
                        assert!(a.items.iter().all(|&k| (11..=13).contains(&k)));
                    }
                }
            }
        }
        assert!(carousel(2, 8, None, &mut r).is_err());
        assert!(carousel(3, 11, Some(30), &mut r).is_err());
    }
}
