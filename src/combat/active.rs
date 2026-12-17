//! Abilities that change subsequent attacks. One primary packet retains
//! on-hit behavior even when a volley has many damage packets.
use super::{hits::Motion, *};
use crate::unit::mul_div;

impl Fight {
    pub(super) fn ring(
        &mut self,
        i: usize,
        j: usize,
        foes: &[usize],
        mut power: crate::study::calibrated::Amount,
        critical: bool,
    ) {
        let u = &mut self.units[i];
        let mut color = u
            .study
            .as_ref()
            .and_then(|s| s.personal.colors.get((u.casts - 1) as usize))
            .copied();
        if color == Some(Color::Gold) {
            u.study.as_mut().unwrap().personal.earned += 1;
            let mut r = stream(self.key, 16, self.slot[i]);
            for _ in 1..u.casts {
                r.word();
            }
            color = Some([Color::Red, Color::Green, Color::Blue][r.below(3)]);
        }
        match color {
            Some(Color::Red) => power = power.ratio(120, 100),
            Some(Color::Blue) => u.mana = u.cap.min(u.mana + 10),
            _ => (),
        }
        // The observed slash returns to its starting hex. Its short forward
        // corridor can hit the back edge of a melee cluster, not a distant carry.
        let (x, y) = crate::grid::center(u.cell);
        let (dx, dy) = crate::grid::center(self.units[j].cell);
        let (dx, dy) = (dx - x, dy - y);
        for &k in foes {
            let (a, b) = crate::grid::center(self.units[k].cell);
            let (a, b) = (a - x, b - y);
            if k != j
                && (self.dist(i, k) > 2
                    || self.dist(j, k) > 1
                    || a * dx + 3 * b * dy <= 0
                    || 3 * (dx * b - dy * a).pow(2) > 4 * (dx * dx + 3 * dy * dy))
            {
                continue;
            }
            let v = if k == j { power } else { power.ratio(1, 2) };
            self.queue(
                Hit {
                    lifesteal: if color == Some(Color::Green) { 20 } else { 0 },
                    critical,
                    remainder: v.fraction(),
                    ..Hit::new(i, k, v.whole(), false)
                },
                2,
            );
        }
    }
    pub(super) fn shotgun(&mut self, main: Hit, dt: i32) {
        let i = main.src;
        let j = main.dst;
        let foes = self.available(1 - self.side(i));
        let mut targets = self.cone(i, j, &foes, 2);
        targets.retain(|&k| k != j);
        targets.insert(0, j);
        for n in 0..5 {
            self.queue(
                Hit {
                    dst: targets[n % targets.len()],
                    motion: if n == 0 {
                        Motion::Teleport
                    } else {
                        Motion::None
                    },
                    basic: n == 0,
                    stun: if n == 0 { main.stun } else { 0 },
                    ..main
                },
                dt,
            );
        }
    }
    pub(super) fn violin(&mut self, main: Hit, dt: i32, voices: i32, amount: i32) {
        let i = main.src;
        let mut line = vec![main.dst];
        if self.units[i].attacks >= 13 {
            let foes = self.available(1 - self.side(i));
            line = self.through(i, main.dst, &foes);
        }
        let mut factor = 10000;
        for (n, j) in line.into_iter().enumerate() {
            let raw = mul_div(main.raw, factor, 10000);
            if raw <= 0 {
                break;
            }
            self.queue(
                Hit {
                    dst: j,
                    raw,
                    basic: n == 0,
                    stun: if n == 0 { main.stun } else { 0 },
                    ..main
                },
                dt,
            );
            let extra = mul_div(amount, factor, 10000);
            if extra > 0 {
                for _ in 0..voices {
                    self.queue(Hit::new(i, j, extra, false), dt);
                }
            }
            factor = factor * 40 / 100;
        }
    }
    pub(super) fn sword_rain(&mut self, i: usize, t: i32) {
        let u = &self.units[i];
        let Some(s) = &u.study else {
            return;
        };
        if s.personal.rain_end != t {
            return;
        }
        let (n, z, p) = (s.personal.swords, u.tier, u.power);
        let foes = self.available(1 - self.side(i));
        let target = u
            .target
            .filter(|j| foes.contains(j))
            .or_else(|| self.nearest(i, &foes).first().copied());
        let Some(j) = target else {
            return;
        };
        let critical = self.spell_roll(i);
        let scale = |n| {
            if critical {
                mul_div(n, self.units[i].crit_percent(), 100)
            } else {
                n
            }
        };
        let area = scale(mul_div([180, 270, 2000][z], p, 100));
        let extra = scale(mul_div([45, 68, 480][z], p, 100));
        for dst in foes {
            if self.dist(j, dst) <= 2 {
                self.pending[t as usize].push(Hit {
                    critical,
                    trigger: Trigger::Cast,
                    launch: t - 16,
                    ..Hit::new(i, dst, area, true)
                });
            }
        }
        for _ in 0..n {
            self.pending[t as usize].push(Hit {
                critical,
                trigger: Trigger::Cast,
                launch: t - 16,
                ..Hit::new(i, j, extra, true)
            });
        }
        let u = &mut self.units[i];
        let s = &mut u.study.as_mut().unwrap().personal;
        s.swords = 0;
        s.rain_end = 0;
        u.extra_speed = 0;
    }
}
