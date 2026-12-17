//! Battle-only actors have stable indices after the two deployed teams.
//! Reserve birth slots before the first frame, so later deaths never reindex
//! pending hits, original board positions, masks or observer records.
use super::*;
use crate::{rules::Stats, unit::mul_div};

const IDOL: usize = 94;
const GHOUL: usize = 95;
const MAIDEN: usize = 96;
const VOID: usize = 97;
pub(super) const DUMMY: usize = 98;
pub(super) const STATUE: usize = 99;
const STONE: Stats = Stats {
    key: STATUE,
    ..STATIONARY
};
const STATIONARY: Stats = Stats {
    key: DUMMY,
    role: Role::Tank,
    armor: 0,
    resist: 0,
    speed: 0,
    ..BASE
};
pub(crate) const MAX_ACTORS: usize = 128;

const BASE: Stats = Stats {
    key: GHOUL,
    cost: 0,
    gated: true,
    supply: 0,
    role: Role::Fighter,
    groups: 0,
    hp: [0; 4],
    ad: [0; 3],
    speed: 70,
    armor: 30,
    resist: 30,
    reach: 1,
    start: 0,
    cap: 0,
    mana_lock: 0,
    action_lock: 0,
    delay: 0,
    stun: 0,
    power: [0; 3],
    physical: true,
    shield: [0; 3],
    heal: [0; 3],
    share: false,
    area: 0,
    duration: 0,
    repeat: 0,
    shield_pct: 0,
    heal_pct: 0,
    health_power: 0,
    lifesteal: 0,
    nearest: 0,
    self_centered: false,
    gain_health: [0; 3],
};
const ROCK: Stats = Stats {
    key: IDOL,
    role: Role::Tank,
    armor: 60,
    resist: 60,
    start: 30,
    cap: 80,
    delay: 2,
    action_lock: 4,
    mana_lock: 4,
    ..BASE
};
const IRON: Stats = Stats {
    key: MAIDEN,
    ..BASE
};
const SPAWN: Stats = Stats {
    key: VOID,
    role: Role::Tank,
    ..BASE
};
pub(crate) fn stats(key: usize) -> &'static Stats {
    match key {
        IDOL => &ROCK,
        GHOUL => &BASE,
        MAIDEN => &IRON,
        VOID => &SPAWN,
        DUMMY => &STATIONARY,
        STATUE => &STONE,
        _ => unreachable!("invalid actor"),
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Summon {
    pub index: usize,
    pub side: usize,
    pub kind: &'static str,
    pub born: Option<i32>,
    pub cell: Option<usize>,
    pub max_hp: i32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub estimated_panel: bool,
    pub attack: i32,
}

fn rock_tier(n: usize) -> usize {
    match n {
        0..=3 => 0,
        4 => 1,
        5 | 6 => 2,
        _ => 3,
    }
}
fn level(stage: usize) -> usize {
    stage.clamp(1, 7) - 1
}

impl Fight {
    fn reserve(&mut self, side: usize, key: usize, hp: i32, attack: i32) -> usize {
        let index = self.units.len();
        assert!(index < MAX_ACTORS);
        let serial = self.summons.len();
        let slot = 56 + serial;
        let s = if key == 91 {
            &crate::rules::RULES.units[key]
        } else {
            stats(key)
        };
        let actor = Unit {
            key,
            cell: if side == 0 { 28 } else { 27 },
            max: hp,
            attack,
            armor: s.armor,
            resist: s.resist,
            tempo: s.speed,
            charge: 260,
            cap: if key == IDOL && self.teams[side].rock >= 5 {
                80
            } else {
                0
            },
            mana: if key == IDOL && self.teams[side].rock >= 5 {
                30
            } else {
                0
            },
            amp: 100,
            power: 100,
            sustain: 100,
            action: "out",
            tie: stream(self.key, 9, slot).tie(),
            ..Default::default()
        };
        let kind = match key {
            91 => "copy",
            IDOL => "idol",
            GHOUL => "ghoul",
            MAIDEN => "maiden",
            VOID => "void",
            DUMMY => "dummy",
            STATUE => "statue",
            _ => unreachable!(),
        };
        self.summons.push(Summon {
            index,
            side,
            kind,
            born: None,
            cell: None,
            max_hp: hp,
            estimated_panel: false,
            attack,
        });
        self.units.push(actor);
        self.slot.push(slot);
        self.crit.push(None);
        self.counter.push(None);
        self.sides[side].push(index);
        self.order.push(index);
        index
    }

    fn spawn(&mut self, i: usize, preferred: usize, own_half: bool) {
        let side = self.side(i);
        let busy = self
            .units
            .iter()
            .filter(|v| v.hp > 0)
            .fold(0u64, |mask, v| mask | (1 << v.cell));
        let cell = (0..56)
            .filter(|&p| (!own_half || ((p >= 28) == (side == 0))) && (busy & (1 << p)) == 0)
            .min_by_key(|&p| (radius(preferred, p), if side == 0 { p } else { 55 - p }));
        let Some(cell) = cell else {
            return;
        };
        let record = &mut self.summons[i - self.ordinary];
        record.born = Some(self.now);
        record.cell = Some(cell);
        let v = &mut self.units[i];
        v.hp = v.max;
        v.cell = cell;
        v.action = "spawn";
        if v.key == IDOL {
            v.power += 10 * (self.teams[side].rock_stars as i32 - 3).max(0);
        }
    }

    fn space_on_board(&self, side: usize) -> bool {
        self.sides[side]
            .iter()
            .filter(|&&k| self.units[k].hp > 0)
            .count()
            < 28
    }
    pub(super) fn reserve_summons(
        &mut self,
        choices: [OpeningChoices; 2],
        templates: [Option<Unit>; 2],
        history: [Option<&AugmentHistory>; 2],
    ) {
        for side in [usize::from(self.flip), usize::from(!self.flip)] {
            if let Some(h) = history[side] {
                for d in &h.dummies {
                    if self.space_on_board(side) {
                        self.reserve_dummy(side, d);
                    }
                }
            }
            let n = self.teams[side].rock;
            if n >= 3 && self.space_on_board(side) {
                let z = rock_tier(n);
                let stars = self.teams[side].rock_stars as i32;
                // The input table has a single stage 1/2 column. Applying
                // stellar growth above three stars is an estimate.
                let scale = [
                    [75, 135, 240, 305, 375],
                    [100, 145, 260, 385, 525],
                    [80, 170, 330, 500, 650],
                    [120, 325, 475, 750, 850],
                ][z][self.stage.clamp(2, 6) - 2];
                let hp = scale * 10 * (100 + 35 * (stars - 3).max(0)) / 100;
                let ad = [40, 60, 110, 175][z] * (100 + 10 * (stars - 3).max(0)) / 100;
                let i = self.reserve(side, IDOL, hp, ad);
                let tile = choices[side].idol.unwrap_or_else(|| {
                    (0..28)
                        .filter(|&p| {
                            !self.sides[side].iter().any(|&i| {
                                self.units[i].hp > 0
                                    && self.units[i].cell == if side == 0 { 28 + p } else { 27 - p }
                            })
                        })
                        .min_by_key(|p| {
                            (
                                choices[side].copies & (1 << p) != 0,
                                radius(
                                    if side == 0 { 31 } else { 24 },
                                    if side == 0 { 28 + *p } else { 27 - *p },
                                ),
                            )
                        })
                        .unwrap() as i32
                }) as usize;
                self.spawn(i, if side == 0 { 28 + tile } else { 27 - tile }, true);
            }
            if let Some(template) = &templates[side] {
                let mut cells = choices[side].copies;
                for _ in 0..if template.tier == 2 { 9 } else { 2 } {
                    if !self.space_on_board(side) {
                        break;
                    }
                    let i = self.reserve(side, 91, template.max, template.attack);
                    let mut actor = template.clone();
                    actor.tie = self.units[i].tie;
                    self.units[i] = actor;
                    let anchor = if cells != 0 {
                        let p = cells.trailing_zeros() as usize;
                        cells &= cells - 1;
                        if side == 0 {
                            28 + p
                        } else {
                            27 - p
                        }
                    } else {
                        template.cell
                    };
                    self.spawn(i, anchor, true);
                }
            }
            for k in 0..self.ordinary {
                if !self.space_on_board(side) {
                    break;
                }
                if self.side(k) != side || !self.units[k].wears(Gear::ZzrotPortal) {
                    continue;
                }
                // No exact construct table is available for the locked patch.
                // Use an explicit stage proxy, excluded from player damage.
                let hp = [300, 400, 600, 800, 1000, 1250, 1500][level(self.stage)];
                let i = self.reserve(side, VOID, hp, hp / 15);
                self.spawn(i, self.units[k].cell, true);
            }
            if self.buffs[side].has(Augment::ImmortalizedInTheater) {
                let panel = history[side].and_then(|h| h.statue_panel);
                // One-hit lower-bound placeholder when the panel is unknown.
                // Reserve slots before combat to keep every index stable.
                let count = self.sides[side]
                    .iter()
                    .filter(|&&j| j < self.ordinary)
                    .count()
                    .min(3);
                for _ in 0..count {
                    let i = self.reserve(side, STATUE, panel.map_or(1, |p| p.health), 0);
                    if let Some(p) = panel {
                        self.units[i].armor = p.armor;
                        self.units[i].resist = p.resist;
                    } else {
                        self.summons[i - self.ordinary].estimated_panel = true;
                    }
                }
            }
            let max = self.teams[side].execute;
            for n in 0..max {
                if n == 0 && max == 4 {
                    self.reserve(
                        side,
                        MAIDEN,
                        [1000, 1200, 1300, 1750, 2500, 3000, 3000][level(self.stage)],
                        140,
                    );
                } else {
                    self.reserve(
                        side,
                        GHOUL,
                        [300, 300, 400, 500, 650, 800, 800][level(self.stage)],
                        0,
                    );
                }
            }
        }
    }

    pub(super) fn on_final_death(&mut self, side: usize, j: usize) {
        self.dead_host(j);
        self.move_discs(side, j);
        self.progress_death(side, j);
        self.trait_death(j);
        if self.units[j].key == STATUE && self.teams[side].classical >= 2 {
            for &k in &self.sides[1 - side] {
                if self.units[k].hp > 0 && self.dist(k, j) == 1 {
                    self.units[k].captivate(self.now + 16);
                }
            }
        } else if j < self.ordinary && self.buffs[side].has(Augment::ImmortalizedInTheater) {
            if let Some(a) = self
                .summons
                .iter()
                .find(|a| a.side == side && a.kind == "statue" && a.born.is_none())
            {
                self.spawn(a.index, self.units[j].cell, false);
            }
        }
        if self.has_augments {
            self.augment_death(1 - side, j);
        }
        // A hook follows the current target's final death, irrespective of
        // who delivered the killing blow. Never turn a revive into a kill.
        if self.now < LIMIT {
            for &i in &self.sides[1 - side] {
                let u = &self.units[i];
                if !matches!(u.key, 17 | 75) || u.hp <= 0 || u.target != Some(j) {
                    continue;
                }
                let Some(&next) = self.nearest(i, &self.available(side)).first() else {
                    continue;
                };
                if u.key == 75 {
                    self.pending[self.now as usize + 1].push(Hit {
                        launch: self.now,
                        motion: super::hits::Motion::Pursue,
                        ..Hit::new(i, next, 0, false)
                    });
                    self.units[i].target = Some(next);
                    continue;
                }
                let raw = u.mixed([90, 135, 210, 355], [0; 4]);
                self.pending[self.now as usize + 1].push(Hit {
                    launch: self.now,
                    motion: super::hits::Motion::Teleport,
                    tracking: true,
                    ..Hit::new(i, next, raw, false)
                });
                self.units[i].target = Some(next);
            }
        }
        if j < self.ordinary && self.teams[1 - side].execute > 0 {
            self.teams[1 - side].execute -= 1;
            self.raise_ghoul(1 - side, j);
        }
    }
    fn raise_ghoul(&mut self, side: usize, j: usize) {
        let Some(i) = self
            .summons
            .iter()
            .find(|a| a.side == side && a.born.is_none() && matches!(a.kind, "maiden" | "ghoul"))
            .map(|a| a.index)
        else {
            return;
        };
        if self.units[i].key == GHOUL {
            // Damage columns for the ghoul are trait tiers, not stages.
            let ad = match self.teams[side].pentakill {
                7.. => 85,
                5.. => 56,
                _ => 38,
            };
            self.units[i].attack = ad;
            self.summons[i - self.ordinary].attack = ad;
        }
        self.spawn(i, self.units[j].cell, false);
    }

    pub(super) fn summoned_attack(&mut self, i: usize, j: usize) {
        let t = self.now;
        if let Some(log) = &mut self.ledger {
            log.attacks.push((t, i, j));
        }
        let u = &mut self.units[i];
        u.attacks += 1;
        u.action = "attack";
        u.charge -= 400;
        if u.cap > 0 {
            u.gain(500, t);
        }
        let raw = u.attack * u.ad_x2() / 200;
        self.queue(
            Hit {
                basic: true,
                ..Hit::new(i, j, raw, false)
            },
            1,
        );
    }

    pub(super) fn idol_cast(&mut self, i: usize, j: usize, foes: &[usize]) {
        let t = self.now;
        let z = rock_tier(self.teams[self.side(i)].rock);
        let u = &mut self.units[i];
        u.casts += 1;
        u.mana = 0;
        u.lock = t + 4;
        u.action_lock = t + 4;
        u.action = "pulse";
        let raw = [0, 0, 450, 650][z] * u.power / 100;
        u.heal([0, 0, 200, 275][z] * u.power / 100, t);
        let p = u.cell;
        let paths: Vec<_> = foes
            .iter()
            .map(|&goal| {
                let mut line: Vec<_> = foes
                    .iter()
                    .filter_map(|&k| {
                        ray(p, self.units[goal].cell, self.units[k].cell)
                            .map(|d| (d, self.units[k].tie, k))
                    })
                    .collect();
                line.sort_unstable();
                (line.len(), self.units[goal].tie, goal, line)
            })
            .collect();
        let (_, _, target, line) = paths.into_iter().max().unwrap_or((0, 0, j, vec![]));
        if let Some(log) = &mut self.ledger {
            log.casts.push((t, i, target as i32));
        }
        let mut amount = raw;
        for (_, _, k) in line {
            if amount > 0 {
                self.queue(Hit::new(i, k, amount, true), 2);
            }
            amount = amount * 60 / 100;
        }
    }

    pub(super) fn summon_tick(&mut self, t: i32) {
        for n in 0..self.summons.len() {
            let a = self.summons[n];
            let Some(birth) = a.born else { continue };
            let i = a.index;
            let u = &mut self.units[i];
            if u.hp <= 0 {
                continue;
            }
            match u.key {
                DUMMY
                    if self.teams[a.side].tower == Some(i)
                        && t > birth
                        && (t - birth) % 16 == 0 =>
                {
                    let foes = self.nearest(i, &self.available(1 - a.side));
                    for &j in foes.iter().take(3) {
                        self.pending[t as usize].push(Hit {
                            launch: t,
                            no_mana: true,
                            school: School::True,
                            ..Hit::new(i, j, self.units[j].max / 20, false)
                        });
                    }
                }
                GHOUL => u.tempo = 70 + 210 * (16 - (t - birth)).max(0) / 16,
                MAIDEN if (t - birth) % 12 == 0 => u.tempo = (u.tempo * 130 / 100).min(400),
                IDOL if self.teams[a.side].rock >= 7 && t % 12 == 0 => {
                    let amount = mul_div(std::mem::take(&mut self.teams[a.side].echo), 18, 100);
                    if amount == 0 {
                        continue;
                    }
                    let foes = self.nearest(i, &self.available(1 - a.side));
                    for &j in foes.iter().cycle().take(2) {
                        self.pending[t as usize].push(Hit {
                            launch: t,
                            ..Hit::new(i, j, amount, true)
                        });
                    }
                }
                _ => (),
            }
        }
    }

    pub(super) fn rock_contact(&mut self, i: usize, actual: i32) {
        let side = self.side(i);
        if self.teams[side].rock < 4
            || actual <= 0
            || !(self.units[i].stats().has(13) || self.units[i].wears(Gear::RockEmblem))
        {
            return;
        }
        self.teams[side].echo += actual;
        if let Some(idol) = self
            .summons
            .iter()
            .find(|a| a.side == side && a.kind == "idol")
        {
            self.units[idol.index].heal(actual / 10, self.now);
        }
    }
}

impl Fight {
    fn reserve_dummy(&mut self, side: usize, d: &Dummy) {
        let gear = d.gear();
        let flat = d.health + gear.iter().map(|g| g.health()).sum::<i32>();
        let pct = gear.iter().map(|g| g.health_pct()).sum::<i32>();
        let hp = mul_div(flat, 100 + pct, 100);
        let index = self.reserve(side, DUMMY, hp, 0);
        self.summons[index - self.ordinary].kind = d.name();
        let u = &mut self.units[index];
        u.charge = 0;
        u.armor = d.armor;
        u.resist = d.resist;
        u.equip_opening(
            &gear,
            crate::study::Deployment {
                base: d.health,
                flat,
                duo: false,
                levels: (pct, pct),
                cadence: false,
                legacy_aura: None,
                gold: 0,
            },
        );
        let state = u.study.get_or_insert_with(Default::default);
        match d.source {
            70 => self.teams[side].tower = Some(index),
            109 => {
                self.teams[side].sacrifice = Some(index);
                state.benefits.reduction += 60;
            }
            184 => self.teams[side].pinata = true,
            _ => (),
        }
        self.has_stoneplate |= state.stoneplates > 0;
        self.has_equipment_auras |= u.wears(Gear::IonicSpark) || u.wears(Gear::Evenshroud);
        let cell = d.cell as usize;
        self.spawn(index, if side == 0 { 28 + cell } else { 27 - cell }, true);
    }
}
