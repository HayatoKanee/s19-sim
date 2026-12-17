//! In-fight objective accounting. Enabled only for a qualifying objective.
//! The first award uses one strongest recent contributor. The follow-up
//! credits the nominated champion in a wider window, once per final death.
use super::*;
use crate::season::tours::{Credit, Opening};
use std::cmp::Reverse;

struct Candidate {
    unit: usize,
    key: usize,
    count: u16,
    last: [i32; 56],
}
#[derive(Default)]
pub(super) struct Tracker {
    heart: u128,
    candidates: Vec<Candidate>,
    light: Option<usize>,
    remix: u128,
}
impl Tracker {
    pub fn damage(
        &mut self,
        src: usize,
        dst: usize,
        t: i32,
        amount: i32,
        school: School,
        c: &mut Credit,
    ) {
        if self.heart & (1 << src) != 0 {
            match school {
                School::Physical => c.physical += amount,
                School::Magic => c.magic += amount,
                _ => (),
            }
        }
        if dst < 56 && amount > 0 {
            if let Some(v) = self.candidates.iter_mut().find(|v| v.unit == src) {
                v.last[dst] = t;
            }
        }
    }
    pub fn mitigate(&self, j: usize, amount: i32, c: &mut Credit) {
        if self.heart & (1 << j) != 0 {
            c.mitigated += amount;
        }
    }
    pub fn death(&mut self, src: usize, j: usize, t: i32, c: &mut Credit) {
        if self.remix & (1 << src) != 0 {
            c.remix_kills += 1;
        }
        if let Some(k) = self.light {
            if self
                .candidates
                .iter()
                .any(|v| v.key == k && t - v.last[j] <= 3)
            {
                c.takedowns += 1;
            }
        } else if let Some(v) = self.candidates.iter_mut().find(|v| t - v.last[j] <= 2) {
            v.count += 1;
            if v.count >= 5 {
                self.light = Some(v.key);
                c.nominated = Some(v.key);
            }
        }
    }
}
impl Fight {
    pub(super) fn start_tour(
        &mut self,
        side: usize,
        setup: Opening,
        gear: &[Vec<Gear>],
        choices: OpeningChoices,
    ) {
        if !setup.pentakill && !setup.heart && !setup.remix {
            return;
        }
        let mut tracker = Tracker {
            light: setup.lightbringer,
            ..Default::default()
        };
        let start = if side == 0 { 0 } else { self.split };
        for &i in &self.sides[side] {
            let u = &mut self.units[i];
            let g = gear.get(i - start).map_or(&[][..], Vec::as_slice);
            let member = crate::study::lineup::membership(u.key, g, Model::Calibrated)
                | choices.feature.bits(u.key);
            if setup.heart && member & (1 << 6) != 0 {
                tracker.heart |= 1 << i;
                u.study
                    .get_or_insert_with(Default::default)
                    .personal
                    .tour_restored = Some(0);
            }
            if setup.remix && member & (1 << 7) != 0 {
                tracker.remix |= 1 << i;
            }
            if setup.pentakill && member & (1 << 2) != 0 {
                tracker.candidates.push(Candidate {
                    unit: i,
                    key: u.key,
                    count: 0,
                    last: [-1000; 56],
                });
            }
        }
        tracker.candidates.sort_unstable_by_key(|v| {
            let u = &self.units[v.unit];
            (
                Reverse(u.four_star),
                Reverse(u.tier),
                Reverse(gear.get(v.unit - start).map_or(0, Vec::len)),
                u.tie,
            )
        });
        self.teams[side].tracker = Some(Box::new(tracker));
        self.teams[side].counters.tour = Some(Default::default());
    }
    pub(super) fn finalize_tours(&mut self) {
        for (side, team) in self.teams.iter_mut().enumerate() {
            if let Some(c) = &mut team.counters.tour {
                // Track actual restored HP. Receiver attribution is a proxy
                // for externally supplied healing, with no barrier credit.
                c.restored = self.sides[side]
                    .iter()
                    .filter(|&&i| i < self.ordinary)
                    .filter_map(|&i| self.units[i].study.as_ref()?.personal.tour_restored)
                    .sum();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_kill_windows_have_one_recipient_and_a_revival_is_not_a_final_death() {
        let mut t = Tracker::default();
        for i in [0, 1] {
            t.candidates.push(Candidate {
                unit: i,
                key: [68, 22][i],
                last: [-1000; 56],
                count: 0,
            });
        }
        let mut c = Credit::default();
        for victim in 2..7 {
            t.damage(0, victim, 5, 100, School::Physical, &mut c);
            t.damage(1, victim, 6, 100, School::Magic, &mut c);
            t.death(1, victim, 7, &mut c);
        }
        assert_eq!(c.nominated, Some(68));
        assert_eq!(t.candidates[1].count, 0);
        assert_eq!(c.takedowns, 0);
        t.damage(0, 8, 5, 100, School::Magic, &mut c);
        t.death(1, 8, 9, &mut c);
        assert_eq!(c.takedowns, 0);
        t.damage(0, 9, 6, 100, School::Magic, &mut c);
        t.death(1, 9, 9, &mut c);
        assert_eq!(c.takedowns, 1);
    }
}
