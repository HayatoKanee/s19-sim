//! Hypotheses for dice outcomes in the optional season experiment.
//! Single-die results are tabulated separately from three-die totals.
//! The ordered 626 and triples must be removed before summing.
use crate::rng::Random;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Roll {
    pub id: u16,
    pub stage: usize,
    pub faces: Vec<u8>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Prize {
    Single(u8),
    Total(usize),
    Egg,
    LowTriple,
    HighTriple,
    Stage { stage: usize, row: usize },
}
pub(crate) fn observed_stage(id: u16, stage: usize) -> bool {
    matches!((id, stage), (196, 2) | (171, 3) | (285, 2..=4))
}
impl Roll {
    pub(crate) fn sample(id: u16, stage: usize, rng: &mut Random) -> Self {
        let count = if id == 196 { 1 } else { 3 };
        Self {
            id,
            stage,
            faces: (0..count).map(|_| 1 + rng.below(6) as u8).collect(),
        }
    }
    pub(crate) fn prize(&self) -> Result<Prize, &'static str> {
        if !observed_stage(self.id, self.stage) || self.faces.iter().any(|v| !(1..=6).contains(v)) {
            return Err("invalid die, stage or card");
        }
        if self.id == 196 {
            return match self.faces.as_slice() {
                [n] => Ok(Prize::Single(*n)),
                _ => Err("expected one die"),
            };
        }
        let &[a, b, c] = self.faces.as_slice() else {
            return Err("expected three dice");
        };
        let triple = a == b && b == c;
        let row = if triple {
            4
        } else {
            match a + b + c {
                4..=8 => 0,
                9..=11 => 1,
                12..=15 => 2,
                16..=17 => 3,
                _ => unreachable!(),
            }
        };
        Ok(if self.id == 285 {
            Prize::Stage {
                stage: self.stage,
                row,
            }
        } else if (a, b, c) == (6, 2, 6) {
            Prize::Egg
        } else if triple {
            if a <= 3 {
                Prize::LowTriple
            } else {
                Prize::HighTriple
            }
        } else {
            Prize::Total(row)
        })
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Chaos {
    Gold,
    Experience,
    Rolls,
    Gloves,
    Radiant,
    Chests,
    Parts,
    Spatula,
    Egg,
    Golem,
}

impl Chaos {
    // Nine equal rows in the patch 19.1 table, each displayed as 11%.
    // The disputed golem outcome is only accepted via a recording.
    pub(crate) const DRAW: [Self; 9] = [
        Self::Gold,
        Self::Experience,
        Self::Rolls,
        Self::Gloves,
        Self::Radiant,
        Self::Chests,
        Self::Parts,
        Self::Spatula,
        Self::Egg,
    ];
    pub(crate) fn sample(rng: &mut Random) -> Self {
        Self::DRAW[rng.below(Self::DRAW.len())]
    }
}

pub(crate) fn golden_prize(ticket: usize) -> u8 {
    if ticket < 60 {
        (ticket / 15 + 1) as u8
    } else {
        (5 + (ticket - 60) / 10) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_ordered_triple_has_exactly_one_reward_per_table() {
        for id in [171, 285] {
            let mut hits = [0; 7];
            for a in 1..=6 {
                for b in 1..=6 {
                    for c in 1..=6 {
                        let p = Roll {
                            id,
                            stage: 3,
                            faces: vec![a, b, c],
                        }
                        .prize()
                        .unwrap();
                        hits[match p {
                            Prize::Total(n) | Prize::Stage { row: n, .. } => n,
                            Prize::LowTriple => 4,
                            Prize::HighTriple => 5,
                            Prize::Egg => 6,
                            _ => panic!(),
                        }] += 1;
                    }
                }
            }
            assert_eq!(
                hits,
                if id == 171 {
                    [54, 78, 68, 9, 3, 3, 1]
                } else {
                    [54, 78, 69, 9, 6, 0, 0]
                }
            );
        }
    }
}
