//! Reactions to landed damage are resolved before death. They have no
//! attack/cast label in the study and cannot be counted as isolated hits.
use super::{Fight, Gear, GearEvent, Hit, Unit};
use crate::study::lineup::arcanist_bonus;

/// Compute health deltas only for the opt-in equipment replay. Reuse the
/// deployment formulas (including health from items, flat bonuses, percentage
/// scaling and post-cast growth). No hit, RNG state or combat timer is reset.
pub(super) fn scale_recorded(
    b: &super::Battle<'_>,
    side: usize,
    inputs: super::SideInputs<'_>,
    events: &mut [GearEvent],
) {
    let (team, offset, scale) = if side == 0 {
        (b.left, 0, 100)
    } else {
        (b.right, b.left.len(), b.scale)
    };
    let mut gear = inputs.gear.to_vec();
    gear.resize_with(team.len(), Vec::new);
    let ceiling = |index: usize, gear: &[Vec<Gear>]| {
        let units = super::deploy(
            team,
            side != 0,
            b.stage,
            scale,
            b.perks[side],
            super::SideInputs { gear, ..inputs },
        );
        (units[index].max, units[index].growth)
    };
    for event in events {
        let Some(i) = event.holder.checked_sub(offset).filter(|&k| k < team.len()) else {
            continue;
        };
        let before = (event.health != 0).then(|| ceiling(i, &gear));
        if let Some(part) = event.replaces {
            gear[i].retain(|&g| g != part);
        }
        gear[i].push(event.item);
        if let Some((max, growth)) = before {
            let after = ceiling(i, &gear);
            event.health = after.0 - max;
            event.growth = after.1 - growth;
        }
    }
}

impl Fight {
    pub(super) fn equip_recorded(&mut self, event: GearEvent) {
        if event.holder >= self.ordinary || self.units[event.holder].hp <= 0 {
            return;
        }
        if event.item == Gear::ArcanistEmblem {
            // Replay assumption: the new membership contributes immediately.
            // Count deployed keys once, even if a copy has since died.
            let side = self.side(event.holder);
            let mut members = 0u128;
            let roster = self.sides[side]
                .iter()
                .copied()
                .filter(|&k| k < self.ordinary);
            let is_mage = |u: &Unit| u.stats().has(17) || u.wears(Gear::ArcanistEmblem);
            for k in roster.clone() {
                let u = &self.units[k];
                if is_mage(u) {
                    members |= 1 << u.key;
                }
            }
            let before = members.count_ones() as usize;
            members |= 1 << self.units[event.holder].key;
            let after = members.count_ones() as usize;
            for k in roster {
                let u = &mut self.units[k];
                let am = is_mage(u);
                u.power +=
                    arcanist_bonus(am || k == event.holder, after) - arcanist_bonus(am, before);
            }
        }
        event.apply(&mut self.units);
    }
}

impl Unit {
    pub(super) fn ignite(&mut self, src: usize, t: i32, duration: i32, radiant: bool) {
        if self.wears(Gear::Mittens) {
            return;
        }
        if self.burn_src.is_none() || self.burn < t {
            self.burn_next = t + 4;
        }
        let until = t + duration;
        if until >= self.burn {
            self.burn = until;
            self.burn_src = Some(src);
        }
        if radiant {
            let stronger = &mut self
                .study
                .get_or_insert_with(Default::default)
                .items
                .radiant_burn;
            if stronger.is_none_or(|(end, _)| until >= end) {
                *stronger = Some((until, src));
            }
        }
    }
    pub(super) fn burn_packet(&self, t: i32) -> (usize, i32) {
        if let Some((until, src)) = self.study.as_ref().and_then(|s| s.items.radiant_burn) {
            if t <= until {
                return (src, self.max * 2 / 100);
            }
        }
        (self.burn_src.expect("active burn"), self.max / 100)
    }
}

impl Fight {
    fn bearers(&self, target: usize, item: Gear) -> impl Iterator<Item = usize> + '_ {
        self.sides[1 - self.side(target)]
            .iter()
            .copied()
            .filter(move |&j| {
                let u = &self.units[j];
                u.hp > 0
                    && u.recovery <= self.now
                    && u.wears(item)
                    && self.dist(j, target)
                        <= if item == Gear::RadiantEvenshroud {
                            3
                        } else {
                            2
                        }
            })
    }

    pub(super) fn resistance_aura(&self, target: usize, magic: bool) -> bool {
        let gear = if magic {
            Gear::IonicSpark
        } else {
            Gear::Evenshroud
        };
        self.bearers(target, gear).next().is_some()
            || self
                .bearers(
                    target,
                    if magic {
                        Gear::RadiantIonicSpark
                    } else {
                        Gear::RadiantEvenshroud
                    },
                )
                .next()
                .is_some()
    }

    pub(super) fn spark(&mut self, caster: usize) {
        let u = &self.units[caster];
        let raw = u.mana.min(u.cap) * 150 / 100;
        if raw == 0 {
            return;
        }
        let hits = self
            .bearers(caster, Gear::IonicSpark)
            .map(|i| Hit::new(i, caster, raw, true))
            .chain(
                self.bearers(caster, Gear::RadiantIonicSpark)
                    .map(|i| Hit::new(i, caster, u.mana.min(u.cap) * 3, true)),
            )
            .collect::<Vec<_>>();
        self.pending[self.now as usize].extend(hits);
    }

    pub(super) fn sunfire(&mut self, source: usize) {
        let t = self.now;
        let foes = self.available(1 - self.side(source));
        if let Some(j) = foes
            .into_iter()
            .filter(|&j| self.dist(source, j) <= 2)
            .min_by_key(|&j| {
                let v = &self.units[j];
                (
                    v.burn_src.is_some() && v.burn >= t,
                    self.dist(source, j),
                    v.tie,
                )
            })
        {
            let radiant = self.units[source].wears(Gear::RadiantSunfire);
            self.units[j].ignite(source, t, 40, radiant);
        }
    }

    pub(super) fn react(&mut self, j: usize, basic: bool, actual: i32) {
        let t = self.now;
        let side = 1 - self.side(j);
        let v = &mut self.units[j];
        let g = &mut v.study.as_mut().unwrap().items;
        let radiant = g.has(Gear::RadiantBramble);
        if basic && (g.has(Gear::Bramble) || radiant) && t >= g.retaliate {
            g.retaliate = t + 8;
            // Retaliate on the next tick, even for a lethal hit. The
            // current batch is already frozen.
            for k in self.available(side) {
                if self.dist(j, k) == 1 {
                    if let Some(q) = self.pending.get_mut((t + 1) as usize) {
                        q.push(Hit::new(j, k, if radiant { 200 } else { 100 }, true));
                    }
                }
            }
        }
        let v = &mut self.units[j];
        if v.hp == 0 || actual == 0 {
            return;
        }
        if v.artifact().is_some() {
            v.artifact_damaged(t);
        }
        if v.hp * 5 <= v.max * 3 && (v.wears(Gear::Sterak) || v.wears(Gear::RadiantSterak)) {
            let radiant = v.wears(Gear::RadiantSterak);
            let amount = v.shield_amount(v.max * if radiant { 80 } else { 40 } / 100);
            let g = &mut v.study.as_mut().unwrap().items;
            g.remove(if radiant {
                Gear::RadiantSterak
            } else {
                Gear::Sterak
            });
            g.decay_begin = t;
            g.decay_ticks = if radiant { 24 } else { 16 };
            g.initial = amount;
            g.decaying = amount;
            v.shield += amount;
        }
        let radiant = v.wears(Gear::RadiantBloodthirster);
        if 2 * v.hp <= v.max && (v.wears(Gear::Bloodthirster) || radiant) {
            let amount = v.shield_amount(v.max / if radiant { 2 } else { 4 });
            let s = v.study.as_mut().unwrap();
            s.items.remove(if radiant {
                Gear::RadiantBloodthirster
            } else {
                Gear::Bloodthirster
            });
            v.vamp += if radiant { 30 } else { 15 };
            s.reserved += amount;
            v.shield += amount;
        }
        if 5 * v.hp <= 2 * v.max
            && (v.wears(Gear::EdgeOfNight) || v.wears(Gear::RadiantEdgeOfNight))
        {
            let radiant = v.wears(Gear::RadiantEdgeOfNight);
            v.study.as_mut().unwrap().items.remove(if radiant {
                Gear::RadiantEdgeOfNight
            } else {
                Gear::EdgeOfNight
            });
            v.stun = 0;
            v.slow = 0;
            v.shred = 0;
            v.sunder = 0;
            v.weaken = 0;
            v.burn = 0;
            v.burn_next = 0;
            v.burn_src = None;
            v.study.as_mut().unwrap().items.radiant_burn = None;
            v.heal((v.max - v.hp) * if radiant { 100 } else { 15 } / 100, t);
            v.recovery = t + 4;
            for &k in &self.sides[side] {
                if self.units[k].target == Some(j) {
                    self.units[k].target = None;
                }
            }
        }
    }
}
