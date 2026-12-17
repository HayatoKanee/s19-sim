//! Additional packet accounting for the numerical calibration study only.
use super::{Fight, Hit};
use crate::{study::calibrated::Amount, unit::Unit};

impl Unit {
    /// The three-star basic is 130.5 on both sheets. Its displayed AD
    /// rounds to 131. Use the latter only to normalize the stat multiplier.
    pub(super) fn combo_packet(&self, base: Amount) -> (Amount, bool) {
        let normal = 2 * self.stats().ad[self.tier].max(1);
        let ad = self.attack * self.ad_x2();
        if self.power * normal > ad {
            (base.ratio(self.power, 100), true)
        } else {
            (base.ratio(ad, 100 * normal), false)
        }
    }
}

impl Fight {
    /// Split one shared total around the primary location at contact. The
    /// timing of the five additional waves is provisional. Only the direct
    /// hit can spill so a secondary takedown never creates another budget.
    pub(super) fn spotlight(&mut self, i: usize, primary: usize) {
        let u = &self.units[i];
        let delay = u.stats().delay;
        let (p, z, chosen) = (u.power, u.tier, u.selected());
        let shared = [340, 510, 2750][z] * p / 100;
        self.queue(
            Hit {
                allocate: super::hits::Allocation::Spotlight,
                ..Hit::new(i, primary, shared, true)
            },
            delay,
        );
        if chosen {
            let wave = [35, 52, 72][z] * p / 100;
            for _ in 0..5 {
                self.queue(Hit::new(i, primary, wave, true), delay);
            }
        }
    }

    pub(super) fn spotlight_overflow(
        &mut self,
        i: usize,
        victim: usize,
        remaining: &[usize],
        raw: i32,
    ) {
        let mut targets = self.nearest(victim, remaining);
        targets.truncate(2);
        let count = targets.len() as i32;
        for (n, j) in targets.into_iter().enumerate() {
            let part = raw / count + i32::from((n as i32) < raw % count);
            if part > 0 {
                self.queue(Hit::new(i, j, part, true), 1);
            }
        }
    }

    pub(super) fn combo(&mut self, i: usize, primary: usize, foes: &[usize], crit: bool) {
        let u = &self.units[i];
        let s = u.stats();
        let z = u.tier;
        let (each, magic) = u.combo_packet(Amount::points([42, 63, 350][z]));
        let (finish, _) = u.combo_packet(Amount::points([235, 350, 1500][z]));
        let pct = if crit { u.crit_percent() } else { 100 };
        let packet = |target, base: Amount| {
            let a = base.ratio(pct, 100);
            Hit {
                critical: crit,
                remainder: a.fraction(),
                ..Hit::new(i, target, a.whole(), magic)
            }
        };
        let strikes = [10, 10, 30][z] + 2 * i32::from(u.selected());
        // Primary share is published. Assign leftover strikes to the nearest
        // other recipients in turn. Neither the tie order nor the interval
        // to the finishing hit has independent timing evidence.
        let mut nearby: Vec<_> = foes.iter().copied().filter(|&j| j != primary).collect();
        nearby.sort_by_key(|&j| (self.dist(primary, j), self.units[j].tie));
        nearby.truncate(2);
        let direct = if nearby.is_empty() {
            strikes
        } else {
            (strikes * 6 + 5) / 10
        };
        for n in 0..strikes {
            let target = if n < direct {
                primary
            } else {
                nearby[((n - direct) as usize) % nearby.len()]
            };
            self.queue(packet(target, each), s.delay);
        }
        self.queue(packet(primary, finish), s.delay + 1);
    }
}
