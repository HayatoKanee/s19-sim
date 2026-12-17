//! Calibrated timed, on-contact and on-death augment hooks. All counters
//! and the tiny choice set belong to one fight. No client RNG is consumed.
use super::*;
use crate::unit::mul_div;
use std::cmp::Reverse;
use Augment::*;

#[derive(Clone, Copy, Default)]
pub(super) struct Effects {
    tags: u128,
    pub idol_takedowns: i32,
    pub mana_spent: i32,
    pub corrosion: u128,
    pub ionic: usize,
}
impl Effects {
    pub fn new(tags: &[Augment], history: Option<&AugmentHistory>) -> Self {
        let mut effects = Self::default();
        for &tag in tags {
            effects.tags |= 1 << (tag as usize);
        }
        if effects.has(Deathbringer) {
            effects.idol_takedowns =
                i32::from(history.and_then(|h| h.idol_takedowns).unwrap_or_default());
        }
        effects
    }
    pub fn has(&self, tag: Augment) -> bool {
        self.tags & (1 << (tag as usize)) != 0
    }
    pub fn armed(self) -> bool {
        self.has(ArmedAndGenerous)
    }
    pub fn cursed(self) -> bool {
        self.has(CursedCrown)
    }
}

fn member(u: &Unit, group: usize, item: Gear) -> bool {
    u.stats().has(group) || u.wears(item) || u.traits().feature.bits(u.key) & (1 << group) != 0
}
impl Fight {
    fn idol_index(&self, side: usize) -> Option<usize> {
        self.summons
            .iter()
            .find(|a| a.side == side && a.kind == "idol")
            .map(|a| a.index)
    }
    pub(super) fn start_augments(&mut self) {
        for side in 0..2 {
            let buffs = self.buffs[side];
            let mut ionic = 0u128;
            for &i in &self.sides[side] {
                if i >= self.ordinary {
                    continue;
                }
                let u = &mut self.units[i];
                if member(u, 0, Gear::IonicEmblem) {
                    ionic |= 1 << u.key;
                }
                if buffs.has(MadScience) {
                    if stream(self.key, 15, self.slot[i]).below(2) == 0 {
                        let health = u.max * 12 / 100;
                        u.hp += health;
                        u.max += health;
                        u.bonus += 20;
                        u.power += 20;
                    } else {
                        u.tempo += round(20 * u.stats().speed);
                        u.study
                            .get_or_insert_with(Default::default)
                            .benefits
                            .reduction += 11;
                    }
                }
                if buffs.has(InfinityProtection) && u.wears(Gear::InfinityForce) {
                    let row = u.cell / 7;
                    for &k in &self.sides[side] {
                        let v = &mut self.units[k];
                        if v.cell / 7 == row && v.hp > 0 {
                            let shield = v.shield_amount(mul_div(v.max, 15, 100));
                            v.shield += shield;
                            v.study.get_or_insert_with(Default::default).reserved += shield;
                        }
                    }
                }
            }
            self.buffs[side].ionic = ionic.count_ones() as usize;
            if buffs.has(Corrosion) {
                for &j in &self.sides[1 - side] {
                    if self.units[j].hp > 0 && (14..42).contains(&self.units[j].cell) {
                        self.buffs[side].corrosion |= 1 << j;
                    }
                }
            }
            if buffs.idol_takedowns >= 2 {
                self.grow_idol(side, buffs.idol_takedowns / 2);
            }
        }
    }
    fn grow_idol(&mut self, side: usize, stacks: i32) {
        let Some(i) = self.idol_index(side) else {
            return;
        };
        let u = &mut self.units[i];
        if u.hp <= 0 {
            return;
        }
        u.hp += 15 * stacks;
        u.max += 15 * stacks;
        u.bonus += 2 * stacks;
        u.power += 2 * stacks;
    }
    pub(super) fn augment_tick(&mut self, t: i32) {
        if t % 4 != 0 {
            return;
        }
        for side in 0..2 {
            let buffs = self.buffs[side];
            if buffs.tags == 0 {
                continue;
            }
            let second = t / 4;
            let ramp = if buffs.has(SoulAwakening) && t <= 40 {
                3 * second / 2 - 3 * (second - 1) / 2
            } else {
                0
            };
            let late = if buffs.has(BaronsLair) && t > 32 {
                4
            } else {
                0
            };
            let floor = buffs.has(SubmitToThePit);
            let rock = buffs.has(RockAllNite)
                && t % 8 == 0
                && self.idol_index(side).is_some_and(|k| self.units[k].hp > 0);
            let feast = buffs.has(SpiritOfRedemption) && t % 20 == 0;
            let steel = buffs.has(HeartOfSteel) && t % 40 == 0;
            let drop = if t != 48 {
                (0, 0)
            } else if buffs.has(TheDropIi) {
                (16, 12)
            } else if buffs.has(TheDrop) {
                (12, 8)
            } else {
                (0, 0)
            };
            for &i in &self.sides[side] {
                let u = &mut self.units[i];
                if u.hp <= 0 || i >= self.ordinary {
                    continue;
                }
                let gain = ramp
                    + late
                    + 3 * i32::from(floor && (14..42).contains(&u.cell))
                    + i32::from(rock && u.study.as_ref().is_some_and(|s| s.benefits.festival));
                u.bonus += gain;
                u.power += gain;
                if t == 40 && buffs.has(SoulAwakening) {
                    u.study
                        .get_or_insert_with(Default::default)
                        .traits
                        .extra_true += 10;
                }
                if u.power >= 110 && u.study.as_ref().is_some_and(|s| s.benefits.amplified_staff) {
                    u.regen += 2;
                    u.study.as_mut().unwrap().benefits.amplified_staff = false;
                }
                if drop.0 > 0 {
                    u.heal(u.max * drop.0 / 100, t);
                }
                if steel && u.wears(Gear::Steadfast) {
                    u.study
                        .get_or_insert_with(Default::default)
                        .personal
                        .intervals += 1;
                    u.hp += 18;
                    u.max += 18;
                }
                if feast && u.wears(Gear::Visage) {
                    let p = u.cell;
                    for &k in &self.sides[side] {
                        let v = &mut self.units[k];
                        if v.hp > 0 && DIST[p][v.cell] <= 1 {
                            v.heal((v.max - v.hp) * 8 / 100, t);
                        }
                    }
                }
            }
            let rot = t % 8 == 0 && buffs.corrosion != 0;
            let stun = matches!(t, 32 | 72) && buffs.has(ArcaneViktory);
            let sky = t % 12 == 0 && buffs.has(LightUpTheSky);
            if !(rot || stun || sky || drop.1 > 0) {
                continue;
            }
            let source = self.sides[side]
                .iter()
                .copied()
                .find(|&i| self.units[i].hp > 0 && i < self.ordinary);
            for &k in &self.sides[1 - side] {
                let v = &mut self.units[k];
                if v.hp == 0 {
                    continue;
                }
                if rot && buffs.corrosion & (1 << k) != 0 {
                    v.armor -= 3;
                    v.resist -= 3;
                }
                if stun && v.susceptible(t) {
                    v.stun = v.stun.max(t + 6);
                }
                if let Some(i) = source.filter(|_| drop.1 != 0) {
                    self.pending[t as usize].push(Hit {
                        launch: t,
                        school: School::True,
                        ..Hit::new(i, k, v.max * drop.1 / 100, false)
                    });
                }
            }
            if let Some(i) = source.filter(|_| sky) {
                let mut foes = self.available(1 - side);
                foes.sort_by_key(|&k| (Reverse(self.units[k].hp), self.units[k].tie));
                for k in foes.into_iter().take(3) {
                    let raw = self.units[k].max * (5 + buffs.ionic as i32) / 100;
                    self.pending[t as usize].push(Hit {
                        launch: t,
                        ..Hit::new(i, k, raw, true)
                    });
                }
            }
        }
    }
    pub(super) fn augment_cast(&mut self, i: usize, mana: i32) {
        let side = self.side(i);
        if !self.buffs[side].has(OurHeartsAligned) || !member(&self.units[i], 0, Gear::IonicEmblem)
        {
            return;
        }
        self.buffs[side].mana_spent += mana;
        while self.buffs[side].mana_spent >= 650 {
            self.buffs[side].mana_spent -= 650;
            for &k in &self.sides[side] {
                let v = &mut self.units[k];
                if v.hp > 0 && member(v, 0, Gear::IonicEmblem) {
                    v.protect_for(v.max / 10, self.now, 24);
                }
            }
        }
    }

    pub(super) fn augment_contact(&mut self, j: usize, basic: bool) {
        let t = self.now;
        let side = self.side(j);
        let buffs = self.buffs[side];
        if j >= self.ordinary || self.units[j].hp <= 0 || buffs.tags == 0 {
            return;
        }
        let v = &mut self.units[j];
        let speed = v.stats().speed;
        if let Some(s) = &mut v.study {
            let low = v.hp * 2 < v.max;
            if s.benefits.flight > 0 && s.benefits.low != low {
                let extra = round(speed * s.benefits.flight);
                v.tempo += if low { extra } else { -extra };
                s.benefits.low = low;
            }
        }
        if !basic || t == LIMIT || !(buffs.has(Electrocharge) || buffs.has(ElectrochargeIi)) {
            return;
        }
        let state = &mut v.study.get_or_insert_with(Default::default).benefits;
        state.charges += 1;
        if state.charges < 4 || state.charge_cd > t {
            return;
        }
        state.charges = 0;
        state.charge_cd = t + 4;
        let amount = if buffs.has(ElectrochargeIi) { 55 } else { 25 }
            + 11 * (self.stage.clamp(2, 7) as i32 - 2);
        for k in self.available(1 - side) {
            if self.dist(j, k) <= 2 {
                self.pending[t as usize + 1].push(Hit {
                    launch: t,
                    ..Hit::new(j, k, amount, true)
                });
            }
        }
    }
    pub(super) fn augment_death(&mut self, side: usize, j: usize) {
        let buffs = self.buffs[side];
        if buffs.tags == 0 {
            return;
        }
        if buffs.has(HealingOrbs) || buffs.has(HealingOrbsIi) {
            if let Some(i) = self
                .available(side)
                .into_iter()
                .min_by_key(|&i| (self.dist(i, j), self.units[i].tie))
            {
                self.units[i].heal(if buffs.has(HealingOrbsIi) { 575 } else { 250 }, self.now);
            }
        }
        let mut participations = 0;
        let idol = self.idol_index(side);
        for &i in &self.sides[side] {
            let u = &mut self.units[i];
            if u.victims & (1 << j) == 0 {
                continue;
            }
            if buffs.has(Deathbringer) && (Some(i) == idol || member(u, 13, Gear::RockEmblem)) {
                participations += 1;
            }
            if u.hp <= 0 {
                continue;
            }
            if buffs.has(DeadlierBlades) && u.wears(Gear::Deathblade) {
                u.bonus += 1;
            }
            if buffs.has(DeadlierCaps) && u.wears(Gear::Deathcap) {
                u.power += 1;
            }
        }
        if participations > 0 {
            self.teams[side].counters.idol_takedowns += participations as u16;
            self.buffs[side].idol_takedowns += participations;
            self.grow_idol(
                side,
                (self.buffs[side].idol_takedowns / 2) - (buffs.idol_takedowns / 2),
            );
        }
    }
}
