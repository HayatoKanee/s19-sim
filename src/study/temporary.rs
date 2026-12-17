//! Life, attack-speed and recovery windows measured in quarter seconds.
//! Only the calibrated profile schedules these effects.
use super::Study;
use crate::unit::{mul_div, round, Unit};

#[derive(Clone, Copy, Default)]
pub(crate) struct Recovery {
    start: i32,
    ticks: i32,
    amount: i32,
    pub radius: i32,
    pub damage: i32,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Growth {
    start: i32,
    bonus: i32,
    source: usize,
    pulse: i32,
}

#[derive(Default, Clone)]
pub(crate) struct Timers {
    pub boosted: bool,
    pub flurry_bonus: bool,
    pub flurry_carry: i32,
    pub star_allies: i32,
    pub poison_until: i32,
    pub full_blades: bool,
    pub demon_start: i32,
    blocked: Vec<BlockWindow>,
    pub volley_until: i32,
    // Ignore a unit in the middle of a leap for new aim decisions.
    // Existing damage packets still resolve on their scheduled tick.
    pub leap: Option<(i32, i32)>,
    pub guard_pct: i32,
    pub guarded_until: i32,
    roll_ready: i32,
    pub beats: i32,
    pub used: i32,
    pub attack_speed: i32,
    whimsy: Option<(i32, i32)>,
    growth: Option<Growth>,
    recovery: Option<Recovery>,
}

#[derive(Clone)]
struct BlockWindow {
    source: usize,
    launch: i32,
    last: i32,
}

impl Timers {
    /// A fast sequence uses one flat block per recipient. Another caster
    /// or a gap of more than one quarter-second starts a new window.
    pub(crate) fn first_contact(&mut self, source: usize, launch: i32, now: i32) -> bool {
        if let Some(w) = self.blocked.iter_mut().find(|w| w.source == source) {
            let first = w.launch != launch || now - w.last > 1;
            w.launch = launch;
            w.last = now;
            first
        } else {
            self.blocked.push(BlockWindow {
                source,
                launch,
                last: now,
            });
            true
        }
    }
}
impl Study {
    /// The spend thresholds are kept separately from the number of beats
    /// available for the next cast. Only the season layer grants emblems.
    pub fn spend_beats(&mut self, beats: i32) {
        self.timers.beats = beats;
        self.timers.used += beats;
    }
}

impl Unit {
    pub(crate) fn roll_guard(&mut self, t: i32) {
        let timer = &mut self.study.get_or_insert_with(Default::default).timers;
        if t >= timer.roll_ready {
            timer.roll_ready = t + 16;
            timer.guarded_until = t + 8;
            timer.guard_pct = 40;
        }
    }

    /// Four ticks per second. For "while casting" and "briefly" use the
    /// existing action window, not the entire mana lock.
    pub(crate) fn cast_guard(&mut self, t: i32) {
        let (length, guard) = match self.key {
            62 => (12, 15),
            63 => return self.roll_guard(t),
            70 => ([8, 8, 4][self.tier], [15, 15, 50][self.tier]),
            72 => (self.action_lock - t, 30),
            79 => (self.action_lock - t, 40),
            _ => return,
        };
        let timer = &mut self.study.get_or_insert_with(Default::default).timers;
        timer.guarded_until = t + length;
        timer.guard_pct = guard;
    }

    /// Full stacks affect subsequent attacks. Refreshing the cast speed
    /// replaces its expiry without clearing an ally's temporary buff.
    pub(crate) fn finish_blades(&mut self) {
        let timers = &mut self.study.get_or_insert_with(Default::default).timers;
        if !timers.full_blades {
            self.bonus += [30, 30, 500][self.tier];
            timers.full_blades = true;
        }
    }

    pub(crate) fn boost_mundo(&mut self) {
        if self.key != 74 || self.max < 3000 || self.hp == 0 {
            return;
        }
        let state = &mut self.study.get_or_insert_with(Default::default).timers;
        if state.boosted {
            return;
        }
        state.boosted = true;
        let gain = mul_div(self.max, [25, 25, 300][self.tier], 100);
        self.max += gain;
        self.hp += gain;
    }

    pub(crate) fn recover_mundo(&mut self, t: i32) {
        let z = self.tier;
        let amount = [425, 475, 3000][z] * self.power / 100 + self.max * [10, 10, 100][z] / 100;
        let damage = [12, 16, 50][z] * self.power / 100 + self.max * [1, 1, 4][z] / 100;
        self.study
            .get_or_insert_with(Default::default)
            .timers
            .recovery = Some(Recovery {
            amount,
            damage,
            start: t,
            ticks: [20, 20, 14][z],
            radius: [2, 2, 5][z],
        });
    }

    pub(crate) fn recovery_tick(&mut self, t: i32) -> Option<Recovery> {
        let r = self.study.as_ref()?.timers.recovery?;
        let age = t - r.start;
        if age <= 0 || age > r.ticks {
            return None;
        }
        let amount = mul_div(r.amount, age, r.ticks) - mul_div(r.amount, age - 1, r.ticks);
        self.heal(amount, t);
        if age == r.ticks {
            self.study.as_mut().unwrap().timers.recovery = None;
        }
        (age % 4 == 0).then_some(r)
    }

    pub(crate) fn whimsy(&mut self, t: i32, percent: i32) {
        let speed = self.stats().speed;
        let timers = &mut self.study.get_or_insert_with(Default::default).timers;
        timers.whimsy = Some((t, percent));
        timers.attack_speed = round(speed * (percent + 35));
    }

    pub(crate) fn grow(&mut self, source: usize, amount: i32, pulse: i32, t: i32) {
        let timers = &mut self.study.get_or_insert_with(Default::default).timers;
        let previous = timers.growth.replace(Growth {
            start: t,
            bonus: amount,
            pulse,
            source,
        });
        let delta = amount - previous.map_or(0, |g| g.bonus);
        self.max += delta;
        self.hp = (self.hp + delta).max(1);
        self.boost_mundo();
    }

    pub(crate) fn pulse_budget(
        &self,
        model: super::Model,
        t: i32,
    ) -> Option<super::calibrated::Amount> {
        use super::{calibrated::Amount, Model};
        if self.pulse == 0 {
            return None;
        }
        if model == Model::Calibrated && self.key == 45 {
            // The observed neighbouring bar changes every 30 frames at 60 Hz.
            // Anchor the first half-second to the transformation. Later casts
            // change the per-second amount without restarting the interval.
            let age = t - self.study.as_ref()?.timers.demon_start;
            return (age > 0 && age % 2 == 0)
                .then(|| Amount::points(self.pulse).ratio(self.power, 200));
        }
        let interval = if model == Model::Cadence && self.key == 45 {
            2
        } else {
            4
        };
        (t % interval == 0).then(|| Amount::points(self.pulse * self.power / 100))
    }

    pub(crate) fn growth_tick(&mut self, t: i32) -> Option<(usize, i32)> {
        let speed = self.stats().speed;
        let timers = &mut self.study.as_mut()?.timers;
        if let Some((start, percent)) = timers.whimsy {
            let remaining = start + 20 - t;
            if remaining <= 0 {
                timers.whimsy = None;
                timers.attack_speed = 0;
            } else {
                timers.attack_speed = round(speed * (percent * 20 + 35 * remaining) / 20);
            }
        }
        let growth = timers.growth?;
        let age = t - growth.start;
        if age >= 20 {
            // Expiry removes temporary maximum and current HP once. Never
            // resurrect a dead ally or credit a removal as a kill.
            self.max -= growth.bonus;
            if self.hp > 0 {
                self.hp = (self.hp - growth.bonus).max(1);
            }
            timers.growth = None;
        }
        (age > 0 && age <= 20 && age % 4 == 0).then_some((growth.source, growth.pulse))
    }
}
