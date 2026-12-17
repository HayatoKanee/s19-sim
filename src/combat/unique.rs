//! Singleton effects for the reviewed profile. Keep initial choices stable
//! across movement, then reevaluate proximity against the current positions.
use super::*;
use crate::{grid::center, unit::mul_div};

#[derive(Default)]
pub(super) struct Specials {
    pub cow: Option<usize>,
    pub mist: Option<usize>,
    pub wind: Option<usize>,
    pub disco: Option<usize>,
    pub dance: Option<usize>,
    pub drained: u128,
    pub vampire: Option<usize>,
    pub bats: Option<usize>,
    pub partner: Option<usize>,
    pub copies: Option<usize>,
    pub score: bool,
    pub heat: bool,
    pub fan_stars: Option<u16>,
    pub frenzy: bool,
}

impl Fight {
    pub(super) fn unique_opening(&mut self) {
        for side in 0..2 {
            let s = &self.teams[side].special;
            for &i in &self.sides[side] {
                let u = &self.units[i];
                if u.hp <= 0 {
                    continue;
                }
                let key = u.key;
                let alone = key == 33
                    && !self.sides[side]
                        .iter()
                        .any(|&j| j != i && self.units[j].hp > 0 && self.dist(i, j) == 1);
                let u = &mut self.units[i];
                if alone {
                    let stat = [25, 40, 55][u.tier];
                    u.armor += stat;
                    u.resist += stat;
                }
                if matches!(key, 90 | 93) {
                    u.study
                        .get_or_insert_with(Default::default)
                        .personal
                        .unstoppable = true;
                }
                if key == 88 {
                    u.vamp += [30, 30, 100][u.tier]
                }
                if key == 53 {
                    u.study
                        .get_or_insert_with(Default::default)
                        .personal
                        .received = Some(u.shield);
                }
                if Some(i) == s.cow && u.max - u.stats().hp[u.tier] > 450 {
                    u.study
                        .get_or_insert_with(Default::default)
                        .personal
                        .durability = 15;
                }
                if key == 93 {
                    u.convert_music()
                }
            }
            if let Some(i) = s.wind {
                let (x, y) = center(self.units[i].cell);
                let duration = [5, 7, 396][self.units[i].tier];
                // Width and travel rate are provisional. Check the path
                // against the defender's live hex when the front arrives.
                for row in 0..8 {
                    let depth = if side == 0 { y - row } else { row - y };
                    if depth > 0 {
                        self.teams[side].wind.push((depth, x, row, duration))
                    }
                }
            }
            if let Some(i) = self.teams[side].special.dance {
                let friend = self.sides[side]
                    .iter()
                    .copied()
                    .filter(|&j| j != i && self.units[j].hp > 0)
                    .min_by_key(|&j| (self.dist(i, j), self.units[j].tie));
                self.teams[side].special.partner = friend;
                if let Some(j) = friend {
                    for a in [i, j] {
                        let v = &mut self.units[a];
                        v.tempo += round(v.stats().speed * 15);
                        let model = v.study.get_or_insert_with(Default::default);
                        model.burn = model.burn.max(12);
                    }
                }
            }
        }
    }

    pub(super) fn unique_tick(&mut self, side: usize, t: i32) {
        if t > 0 && !self.teams[side].wind.is_empty() {
            for &(arrival, x, row, duration) in &self.teams[side].wind {
                if arrival != t {
                    continue;
                }
                for &j in &self.sides[1 - side] {
                    let v = &mut self.units[j];
                    let (a, b) = center(v.cell);
                    if v.hp > 0 && row == b && (x - a).abs() <= 1 && v.susceptible(t) {
                        v.stun = v.stun.max(t + duration)
                    }
                }
            }
            if t >= 7 {
                self.teams[side].wind.clear()
            }
        }
        if t > 0 && t % 4 == 0 && self.teams[side].special.disco.is_some() {
            for &j in &self.sides[side] {
                let v = &mut self.units[j];
                if v.hp > 0 && v.recovery <= t {
                    v.heal(mul_div(v.max, 8, 1000), t)
                }
            }
        }
    }
    pub(super) fn disco_cast(&mut self, i: usize) {
        let side = self.side(i);
        let s = &mut self.teams[side].special;
        if s.frenzy || s.disco != Some(i) || self.units[i].casts != 5 {
            return;
        }
        s.frenzy = true;
        for &j in &self.sides[side] {
            let v = &mut self.units[j];
            if v.hp > 0 {
                v.tempo += round(v.stats().speed * 125)
            }
        }
    }
    pub(super) fn in_mist(&self, side: usize, j: usize) -> bool {
        self.now < 48
            && self.teams[side]
                .special
                .mist
                .is_some_and(|k| self.units[k].hp > 0 && self.dist(k, j) <= 1)
    }

    pub(super) fn unique_impact(&mut self, i: usize, j: usize, amount: i32) {
        let side = self.side(i);
        if self.teams[side].special.bats == Some(i)
            && self.teams[side].special.drained & (1 << j) == 0
        {
            self.teams[side].special.drained |= 1 << j;
            let [u, v] = self.units.get_disjoint_mut([i, j]).unwrap();
            v.bonus -= 8;
            u.bonus += 8;
        }
        if self.teams[side].special.score {
            self.teams[side].counters.score += amount * if self.units[i].key == 78 { 3 } else { 1 };
        }
        for (index, s, defense) in [(i, side, false), (j, 1 - side, true)] {
            if !self.teams[s].special.heat || index >= self.ordinary {
                continue;
            }
            let u = &mut self.units[index];
            if !u.stats().has(9) && !u.wears(Gear::HyperpopEmblem) {
                continue;
            }
            let counter = &mut u.study.get_or_insert_with(Default::default).personal.heat
                [usize::from(defense)];
            *counter += amount;
            self.teams[s].counters.extra_heat += *counter / 2500;
            *counter %= 2500;
        }
    }
}

impl Unit {
    pub(super) fn convert_music(&mut self) {
        let speed = self.stats().speed;
        let extra = (self.tempo - speed).max(0);
        self.power += self.bonus.max(0) + mul_div(extra, 100, speed.max(1));
        self.bonus = self.bonus.min(0);
        self.tempo -= extra;
    }
    pub(crate) fn count_sustain(&mut self, amount: i32) {
        if self.key != 53 || amount <= 0 {
            return;
        }
        if let Some(total) = self
            .study
            .as_mut()
            .and_then(|s| s.personal.received.as_mut())
        {
            *total += amount;
        }
    }
    pub(super) fn low_guard(&mut self, t: i32) {
        if self.key != 53 || self.hp <= 0 || self.hp * 100 > 35 * self.max {
            return;
        }
        let Some(total) = self.study.as_mut().and_then(|s| s.personal.received.take()) else {
            return;
        };
        if total > 0 {
            self.protect_for(mul_div(total, 40, 100), t, 16)
        }
    }
}
