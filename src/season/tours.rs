//! Optional 19.1C prismatic objectives. Opening conditions, progress from a
//! real match, and rewards affecting the next board are three distinct steps.
use crate::{
    combat::{Gear, Model},
    rules::Piece,
    study::lineup::membership,
};
use serde::{Deserialize, Serialize};

const REMIX: [&[u8; 7]; 5] = [b"LLWLWWL", b"LWLWWLW", b"LWWLWWL", b"WLLWLWW", b"WLWLWLW"];
pub const TARGETS: [i32; 4] = [125000, 75000, 130000, 32000];

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Opening {
    pub heart: bool,
    pub pentakill: bool,
    pub lightbringer: Option<usize>,
    pub remix: bool,
    pub girls: bool,
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Credit {
    pub physical: i32,
    pub magic: i32,
    pub mitigated: i32,
    pub restored: i32,
    pub nominated: Option<usize>,
    pub takedowns: u16,
    pub remix_kills: i32,
}

#[derive(Default, Debug, Serialize)]
pub struct Tours {
    pub active: [bool; 5],
    pub complete: [bool; 5],
    pub signature_cell: Option<i32>,
    pub signatures: Vec<usize>,
    pub lightbringer: Option<usize>,
    pub takedowns: u16,
    pub heart: [i32; 4],
    pub sequence: Option<u8>,
    pub streak: usize,
    pub stars: usize,
    pub missing_four_star: Vec<usize>,
    #[serde(skip)]
    qualifying: [bool; 5],
}
impl Tours {
    pub fn accept(&mut self, id: u16, sequence: Option<u8>, cell: Option<i32>) {
        let group = match id {
            146 | 147 => {
                self.signature_cell = cell.or(Some(3));
                0
            }
            148 | 149 => 1,
            150 | 151 => 2,
            152 => {
                self.sequence = sequence;
                3
            }
            153 | 154 => 4,
            _ => return,
        };
        self.active[group] = true;
    }
    pub(crate) fn open(
        &mut self,
        team: &[Piece],
        gear: &[Vec<Gear>],
        counts: &[usize; 27],
        stars: usize,
        level: usize,
        feature: crate::combat::Band,
    ) -> Option<Opening> {
        if !self.active.contains(&true) {
            return None;
        }
        self.qualifying = [
            counts[0] >= 7,
            counts[2] >= 7,
            counts[6] >= 7,
            counts[7] >= 5,
            stars >= 21,
        ];
        if self.active[0] && self.qualifying[0] {
            for (p, g) in team.iter().zip(gear) {
                if Some(p.2) == self.signature_cell
                    && (membership(p.0, g, Model::Calibrated) | feature.bits(p.0)) & 1 != 0
                    && !self.signatures.contains(&p.0)
                {
                    self.signatures.push(p.0);
                }
            }
            self.complete[0] |= self.signatures.len() >= 10 && counts[0] >= 10;
        }
        self.complete[1] |=
            self.active[1] && self.qualifying[1] && self.takedowns >= 55 && level >= 10;
        self.stars = stars;
        self.complete[4] |= self.active[4] && self.qualifying[4];
        let girls = self.complete[4] && self.qualifying[4];
        self.missing_four_star.clear();
        if girls {
            for (p, g) in team.iter().zip(gear) {
                if (membership(p.0, g, Model::Calibrated) | feature.bits(p.0)) & (1 << 10) != 0
                    && !Model::Calibrated.fourth_sheet(p.0)
                {
                    self.missing_four_star.push(p.0);
                }
            }
        }
        let pentakill = self.active[1] && self.qualifying[1] && !self.complete[1];
        Some(Opening {
            heart: self.active[2] && self.qualifying[2] && !self.complete[2],
            pentakill,
            lightbringer: self.lightbringer.filter(|_| pentakill),
            remix: self.complete[3] && self.qualifying[3],
            girls,
        })
    }
    /// Only call for a real player combat. Ineligible rounds pause the
    /// sequence. For a mismatch retain the longest matching suffix.
    pub fn settle(&mut self, won: Option<bool>, credit: Credit, level: usize) {
        if self.active[1] && self.qualifying[1] && !self.complete[1] {
            if self.lightbringer.is_none() {
                self.lightbringer = credit.nominated;
            }
            if self.lightbringer.is_some() {
                self.takedowns += credit.takedowns;
            }
            self.complete[1] = self.takedowns >= 55 && level >= 10;
        }
        if self.active[2] && self.qualifying[2] && !self.complete[2] {
            for (v, n) in self.heart.iter_mut().zip([
                credit.physical,
                credit.magic,
                credit.mitigated,
                credit.restored,
            ]) {
                *v += n;
            }
            self.complete[2] = self.heart.iter().zip(TARGETS).all(|(&n, goal)| n >= goal);
        }
        if self.active[3] && self.qualifying[3] && !self.complete[3] {
            if let (Some(row), Some(win)) = (self.sequence, won) {
                let seq = REMIX[usize::from(row - 1)];
                let mut v = seq[..self.streak].to_vec();
                v.push(if win { b'W' } else { b'L' });
                self.streak = (0..=v.len())
                    .rev()
                    .find(|&n| v.ends_with(&seq[..n]))
                    .unwrap();
                self.complete[3] = self.streak == seq.len();
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn five_sequences_never_count_missing_members_draws_or_inactive_picks() {
        for row in 1..=5 {
            let mut t = Tours::default();
            t.accept(152, Some(row), None);
            let seq = REMIX[usize::from(row - 1)];
            for &s in seq {
                t.settle(Some(s == b'W'), Default::default(), 9);
            }
            assert_eq!(t.streak, 0);
            t.qualifying[3] = true;
            for &s in seq {
                assert!(!t.complete[3]);
                t.settle(None, Default::default(), 9);
                t.settle(Some(s == b'W'), Default::default(), 9);
            }
            assert!(t.complete[3]);
            t.settle(Some(false), Default::default(), 9);
            assert_eq!(t.streak, 7);
        }
    }
    #[test]
    fn signers_are_distinct_and_all_objectives_gate_on_their_own_threshold() {
        let mut t = Tours::default();
        t.accept(146, None, Some(2));
        t.accept(148, None, None);
        t.accept(150, None, None);
        t.accept(154, None, None);
        let mut c = [0; 27];
        for g in [0, 2, 6] {
            c[g] = 7;
        }
        for key in [0, 0, 12, 15, 25, 36, 47, 52, 56, 61, 75] {
            t.open(
                &[Piece(key, 1, 2, vec![])],
                &[vec![]],
                &c,
                18,
                9,
                Default::default(),
            );
        }
        assert_eq!(t.signatures.len(), 10);
        assert!(!t.complete[0]);
        let v = Credit {
            physical: 125000,
            magic: 75000,
            mitigated: 130000,
            restored: 31999,
            nominated: Some(8),
            takedowns: 55,
            remix_kills: 0,
        };
        t.settle(Some(true), v, 9);
        assert!(!t.complete.contains(&true));
        t.settle(
            Some(false),
            Credit {
                restored: 1,
                ..Default::default()
            },
            9,
        );
        assert!(t.complete[2]);
        c[0] = 10;
        let h = t.open(&[], &[], &c, 21, 10, Default::default()).unwrap();
        assert_eq!(t.complete, [true, true, true, false, true]);
        assert!(h.girls && !h.pentakill && !h.heart);
    }
}
