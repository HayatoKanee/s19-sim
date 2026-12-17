//! Deterministic client combat. The headless path allocates no frame history.
pub use crate::study::lineup::Band;
pub use crate::study::StatuePanel;
use crate::study::{overtime, SideInputs};
pub use crate::study::{
    Augment, AugmentHistory, Color, Dummy, Gear, GearEvent, HolderHistory, InstrumentCoverage,
    Model, OpeningChoices, Progress, Selection, StudyInputs,
};
pub use crate::unit::Frame;
use crate::{
    grid::{radius, ray, route, DIST},
    rng::Random,
    rules::{Piece, Role},
    unit::{deploy, round, Unit},
};
use serde::Serialize;
mod active;
#[cfg(test)]
mod amount_tests;
mod approach;
mod artifacts;
#[cfg(test)]
mod augment_tests;
mod augments;
mod calibration;
mod channels;
mod defense;
#[cfg(test)]
mod defense_tests;
pub use defense::{DamageRecord, DurabilitySources, School};
pub(crate) mod entities;
pub use entities::Summon;
mod equipment;
mod exchange;
mod extra_time;
mod finale;
mod flank;
mod forms;
#[cfg(test)]
mod gear_tests;
mod geometry;
#[cfg(test)]
mod hero_tests;
mod heroes;
mod hits;
mod infection;
#[cfg(test)]
mod invariants;
mod legends;
mod paint;
#[cfg(test)]
mod pattern_tests;
mod patterns;
mod progress;
mod projectile;
#[cfg(test)]
mod review_tests;
mod spells;
#[cfg(test)]
mod team_tests;
mod teams;
mod tours;
mod traffic;
mod unique;
mod volley;
use hits::Hit;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, serde::Deserialize, Ord, PartialOrd,
)]
#[serde(rename_all = "lowercase")]
pub enum Trigger {
    #[default]
    Effect,
    Attack,
    Cast,
}

/// Source and destination index the deployment (left, then right).
/// Kept separate from replay frames so a changed target in flight is visible.
#[derive(Default, Debug)]
pub struct Ledger {
    pub attacks: Vec<(i32, usize, usize)>,
    /// A utility cast has no primary target and uses -1.
    pub casts: Vec<(i32, usize, i32)>,
    pub contacts: Vec<Contact>,
    /// All settled packets, including passive effects, only in damage diagnostics.
    pub damage: Option<Vec<DamageRecord>>,
    /// Exact health caps per tick, including transformations and summons.
    pub maxima: Option<Vec<Vec<i32>>>,
}
#[derive(Serialize, Debug, Clone, Copy)]
pub struct Contact {
    // Already serialized by DamageRecord. Keep the compact replay stable.
    #[serde(skip)]
    pub critical: bool,
    pub launched: i32,
    pub tick: i32,
    pub source: usize,
    pub target: usize,
    pub trigger: Trigger,
    pub displayed: i32,
    pub absorbed: i32,
    pub hp_lost: i32,
    pub overkill: i32,
}
impl Contact {
    pub fn compact(&self) -> impl Serialize {
        (
            self.launched,
            self.tick,
            self.source,
            self.target,
            self.trigger,
            self.displayed,
            self.absorbed,
            self.hp_lost,
            self.overkill,
        )
    }
}

#[derive(Serialize, Debug)]
pub struct ResultData {
    #[serde(skip_serializing_if = "empty_counters")]
    pub counters: [crate::season::quests::Counters; 2],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub summons: Vec<Summon>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub progress: Vec<Progress>,
    pub signed: i32,
    pub ticks: i32,
    pub frames: Vec<Vec<Frame>>,
    pub summary: Vec<(i32, i32)>,
    pub contributions: Vec<(i32, u32)>,
    pub draw_loss: i32,
}
fn empty_counters(value: &[crate::season::quests::Counters; 2]) -> bool {
    value.iter().all(|s| *s == Default::default())
}
pub struct Battle<'a> {
    pub left: &'a [Piece],
    pub right: &'a [Piece],
    pub stage: usize,
    pub perks: [&'a [String]; 2],
    pub scale: i32,
    pub loss: i32,
}
pub(crate) const LIMIT: i32 = 180;
/// Capacity is recycled within a single battle only. No actor, target
/// or draw is cached between ticks.
#[derive(Default)]
struct TickBuffers {
    living: [Vec<usize>; 2],
    moves: Vec<(usize, usize)>,
    impacts: hits::ImpactBuffers,
}

struct Fight {
    model: Model,
    gear_events: Vec<GearEvent>,
    stage: usize,
    has_artifacts: bool,
    buffs: [augments::Effects; 2],
    teams: [teams::Team; 2],
    fishbones: Vec<Option<Box<Random>>>,
    ledger: Option<Ledger>,
    trigger: Trigger,
    units: Vec<Unit>,
    sides: [Vec<usize>; 2],
    split: usize,
    ordinary: usize,
    summons: Vec<Summon>,
    order: Vec<usize>,
    key: [u32; 5],
    flip: bool,
    slot: Vec<usize>,
    movement: Random,
    last_cell: [u8; entities::MAX_ACTORS],
    impacts: Random,
    crit: Vec<Option<Box<Random>>>,
    spell_crit: Vec<Option<Box<Random>>>,
    has_augments: bool,
    has_stoneplate: bool,
    has_equipment_auras: bool,
    counter: Vec<Option<Box<Random>>>,
    now: i32,
    ot: i32,
    pending: Vec<Vec<Hit>>,
}
fn stream(mut key: [u32; 5], channel: u32, slot: usize) -> Random {
    key[0] |= (channel << 8) | slot as u32;
    Random::seed(&key)
}

impl Battle<'_> {
    pub fn run(&self, rng: &mut Random, capture: bool) -> ResultData {
        self.simulate(rng, capture, Model::ClientV4, StudyInputs::default(), None)
            .0
    }
    pub fn study_approach(&self, rng: &mut Random, capture: bool) -> ResultData {
        self.simulate(rng, capture, Model::Approach, StudyInputs::default(), None)
            .0
    }
    /// Run the specified opening without collecting frames, attack records or contacts.
    /// Use the same validated inputs as `measure`. This does not change full-game rules.
    pub fn resolve_opening(
        &self,
        rng: &mut Random,
        model: Model,
        inputs: StudyInputs<'_>,
    ) -> ResultData {
        self.simulate(rng, false, model, inputs, None).0
    }
    /// Offline study only. Named gear is supplied in the original deployment order.
    pub fn measure(
        &self,
        rng: &mut Random,
        model: Model,
        inputs: StudyInputs<'_>,
    ) -> (ResultData, Ledger) {
        let (run, ledger) = self.simulate(rng, true, model, inputs, Some(Ledger::default()));
        (run, ledger.unwrap())
    }
    pub(crate) fn review(
        &self,
        rng: &mut Random,
        model: Model,
        inputs: StudyInputs<'_>,
    ) -> (ResultData, Option<Ledger>) {
        self.simulate(
            rng,
            true,
            model,
            inputs,
            Some(Ledger {
                damage: Some(vec![]),
                maxima: Some(vec![]),
                ..Default::default()
            }),
        )
    }
    /// Inspect the exact damage path without storing board frames.
    pub fn explain_damage(
        &self,
        rng: &mut Random,
        model: Model,
        inputs: StudyInputs<'_>,
    ) -> (ResultData, Vec<DamageRecord>) {
        let diagnostics = Ledger {
            damage: Some(Vec::new()),
            ..Default::default()
        };
        let (result, ledger) = self.simulate(rng, false, model, inputs, Some(diagnostics));
        (result, ledger.unwrap().damage.unwrap())
    }
    fn simulate(
        &self,
        rng: &mut Random,
        capture: bool,
        model: Model,
        inputs: StudyInputs<'_>,
        ledger: Option<Ledger>,
    ) -> (ResultData, Option<Ledger>) {
        let mut f = Fight::new(self, rng, model, inputs, ledger);
        let mut frames = Vec::new();
        let mut buffers = TickBuffers::default();
        let alive = loop {
            if capture {
                frames.push(f.units.iter().map(Unit::frame).collect());
                if let Some(maxima) = f.ledger.as_mut().and_then(|l| l.maxima.as_mut()) {
                    maxima.push(f.units.iter().map(|u| u.max).collect());
                }
            }
            let alive = f
                .sides
                .each_ref()
                .map(|s| s.iter().filter(|&&i| f.units[i].hp > 0).count() as i32);
            if f.now == LIMIT || alive.contains(&0) {
                break alive;
            }
            f.advance(&mut buffers);
        };
        let mut signed = match alive {
            [a, 0] if a > 0 => self.loss + f.survivors(0),
            [0, b] if b > 0 => -self.loss - f.survivors(1),
            _ => 0,
        };
        if signed != 0 && f.buffs[usize::from(signed > 0)].cursed() {
            signed *= 2;
        }
        if model == Model::Calibrated {
            f.finalize_tours();
            if f.has_artifacts {
                f.artifact_income();
            }
        }
        let dead = f
            .units
            .iter()
            .enumerate()
            .fold(0u128, |mask, (j, u)| mask | (((u.hp == 0) as u128) << j));
        (
            ResultData {
                counters: f.teams.each_ref().map(|t| t.counters),
                summons: f.summons,
                progress: if model == Model::Calibrated {
                    f.units[..f.ordinary]
                        .iter()
                        .enumerate()
                        .filter_map(|(i, u)| u.progress(i))
                        .collect()
                } else {
                    Vec::new()
                },
                signed,
                ticks: f.now,
                frames,
                draw_loss: if signed == 0 { self.loss } else { 0 },
                summary: f.units.iter().map(|u| (u.hp, u.dealt)).collect(),
                contributions: f
                    .units
                    .iter()
                    .map(|u| (u.casts, (u.victims & dead).count_ones()))
                    .collect(),
            },
            f.ledger,
        )
    }
}

impl Fight {
    fn new(
        b: &Battle,
        rng: &mut Random,
        model: Model,
        inputs: StudyInputs<'_>,
        ledger: Option<Ledger>,
    ) -> Self {
        let StudyInputs {
            gear_events,
            gear,
            augments,
            history,
            gambler_gold,
            instruments,
            choices,
        } = inputs;
        let side = |s: usize| SideInputs {
            model,
            choices: choices[s],
            gear: gear[s],
            augments: augments[s],
            history: history[s],
            gambler_gold: gambler_gold[s],
        };
        let mut units = deploy(b.left, false, b.stage, 100, b.perks[0], side(0));
        let split = units.len();
        units.extend(deploy(b.right, true, b.stage, b.scale, b.perks[1], side(1)));
        instruments[0].apply(model, b.left, &mut units[..split]);
        instruments[1].apply(model, b.right, &mut units[split..]);
        let n = units.len();
        let mut sides = [(0..split).collect::<Vec<_>>(), (split..n).collect()];
        sides[0].sort_by_key(|&i| units[i].cell);
        sides[1].sort_by_key(|&i| 55 - units[i].cell);
        let ordered = augments.map(|tags| {
            let mut names = tags.to_vec();
            names.sort_unstable();
            names
        });
        let opening = |s: usize| {
            sides[s]
                .iter()
                .map(|&i| {
                    let u = &units[i];
                    (
                        [
                            if s == 1 { 55 - u.cell } else { u.cell } as i32,
                            u.key as i32,
                            u.tier as i32,
                            u.max,
                            u.attack,
                            u.armor,
                            u.resist,
                            u.tempo,
                            u.power,
                            u.crit as i32,
                            u.mana,
                            u.study.as_ref().map_or(0, |s| s.stacks),
                            i32::from(u.study.as_ref().is_some_and(|s| s.instrument > 0)),
                            u.bonus,
                            u.amp,
                            u.regen,
                            u.on_hit_mana(),
                        ],
                        choices[s].signature(
                            u.key,
                            u.study.as_ref().is_some_and(|x| x.instrument > 0),
                            gear[s]
                                .get(if s == 1 { i - split } else { i })
                                .map_or(&[][..], |v| v.as_slice()),
                        ),
                        ordered[s].as_slice(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let extra = |s: usize| {
            (
                choices[s].copies,
                choices[s].idol,
                history[s].map_or(&[][..], |h| h.dummies.as_slice()),
                history[s].and_then(|h| h.statue_panel),
            )
        };
        let flip = (opening(1), extra(1)) < (opening(0), extra(0));
        // K/DA changes the cap only after random stream orientation has been chosen.
        for u in &mut units {
            u.mana = u.mana.min(u.cap);
            if model == Model::Calibrated {
                u.boost_mundo();
            }
            u.enable_study();
        }
        let slot: Vec<_> = units
            .iter()
            .map(|u| if flip { 55 - u.cell } else { u.cell })
            .collect();
        let key = rng.battle_key(n);
        let mut ties = stream(key, 4, 0);
        let mut by_slot: Vec<_> = (0..n).collect();
        by_slot.sort_unstable_by_key(|&i| slot[i]);
        for i in by_slot {
            units[i].tie = ties.tie()
        }
        let streams = || (0..n).map(|_| None).collect();
        let equipped = gear.iter().any(|g| !g.is_empty());
        let mut gear_events = if model == Model::Calibrated {
            gear_events.to_vec()
        } else {
            Vec::new()
        };
        if !gear_events.is_empty() {
            gear_events.sort_by_key(|e| e.tick);
            for s in 0..2 {
                equipment::scale_recorded(b, s, side(s), &mut gear_events);
            }
            gear_events.reverse();
        }
        let has_artifacts =
            model == Model::Calibrated && equipped && units.iter().any(|u| u.artifact().is_some());
        let teams = if model == Model::Calibrated {
            std::array::from_fn(|i| {
                teams::Team::new(
                    &sides[i],
                    &units,
                    if i == 0 { b.left } else { b.right },
                    gear[i],
                    choices[i].feature,
                )
            })
        } else {
            Default::default()
        };
        let mut result = Self {
            buffs: if model == Model::Calibrated {
                std::array::from_fn(|i| augments::Effects::new(augments[i], history[i]))
            } else {
                Default::default()
            },
            teams,
            stage: b.stage,
            has_artifacts,
            fishbones: Vec::new(),
            gear_events,
            model,
            spell_crit: vec![],
            has_augments: augments.iter().any(|a| !a.is_empty()),
            has_equipment_auras: equipped
                && units.iter().any(|u| {
                    u.wears(Gear::IonicSpark)
                        || u.wears(Gear::Evenshroud)
                        || u.wears(Gear::RadiantIonicSpark)
                        || u.wears(Gear::RadiantEvenshroud)
                }),
            has_stoneplate: equipped
                && units
                    .iter()
                    .any(|u| u.study.as_ref().is_some_and(|s| s.stoneplates > 0)),
            ledger,
            trigger: Trigger::Effect,
            units,
            order: sides.concat(),
            sides,
            ordinary: n,
            summons: Vec::new(),
            split,
            slot,
            flip,
            key,
            movement: stream(key, 2, 0),
            last_cell: [56; entities::MAX_ACTORS],
            impacts: stream(key, 3, 0),
            crit: streams(),
            counter: streams(),
            now: 0,
            ot: 0,
            pending: vec![Vec::new(); LIMIT as usize + 1],
        };
        if has_artifacts {
            result.artifact_opening();
        }
        if model == Model::Calibrated {
            if equipped {
                result.support_items();
            }
            for (s, h) in history.iter().enumerate() {
                result.teams[s].solo = h.is_some_and(|h| h.solo_leveling);
                if let Some(setup) = h.and_then(|v| v.tour) {
                    result.start_tour(s, setup, gear[s], choices[s]);
                }
            }
            result.seed_progress(gear, history, choices);
            let templates = std::array::from_fn(|s| {
                let i = result.teams[s].special.copies?;
                let team = if s == 0 { b.left } else { b.right };
                let idx = if s == 0 { i } else { i - split };
                let mut filtered = gear[s].to_vec();
                if let Some(items) = filtered.get_mut(idx) {
                    items.retain(|g| {
                        use crate::season::items::{Category, ITEMS};
                        ITEMS.iter().any(|item| {
                            item.gear == Some(*g)
                                && matches!(
                                    item.kind,
                                    Category::Completed | Category::Radiant | Category::Emblem
                                )
                        })
                    });
                }
                let mut actor = deploy(
                    team,
                    s == 1,
                    b.stage,
                    if s == 0 { 100 } else { b.scale },
                    b.perks[s],
                    SideInputs {
                        gear: &filtered,
                        ..side(s)
                    },
                )
                .swap_remove(idx);
                actor.max = result.units[i].max / 2;
                actor.hp = 0;
                actor.mana = actor.mana.min(actor.cap);
                actor.enable_study();
                Some(actor)
            });
            result.reserve_summons(choices, templates, history);
            if result.has_augments {
                result.start_augments();
                result.hero_tick();
            }
            result.unique_opening();
            result.team_tick(0);
        }
        result
    }
    fn side(&self, i: usize) -> usize {
        if i < self.ordinary {
            usize::from(i >= self.split)
        } else {
            self.summons[i - self.ordinary].side
        }
    }
    fn survivors(&self, side: usize) -> i32 {
        self.sides[side]
            .iter()
            .filter(|&&i| i < self.ordinary && self.units[i].hp > 0)
            .count() as i32
    }
    fn available(&self, side: usize) -> Vec<usize> {
        let mut targets = Vec::new();
        self.available_into(side, &mut targets);
        targets
    }
    fn available_into(&self, side: usize, out: &mut Vec<usize>) {
        out.clear();
        out.reserve(self.sides[side].len());
        for &i in &self.sides[side] {
            let u = &self.units[i];
            if u.hp > 0 && u.recovery <= self.now && !(self.has_artifacts && u.phased(self.now)) {
                out.push(i);
            }
        }
    }
    fn dist(&self, i: usize, j: usize) -> i32 {
        DIST[self.units[i].cell][self.units[j].cell]
    }
    fn nearest(&self, i: usize, foes: &[usize]) -> Vec<usize> {
        let u = &self.units[i];
        let mut targets = foes.to_vec();
        targets.sort_by_key(|&j| {
            let v = &self.units[j];
            let priority = match v.stats().role {
                Role::Tank => 0,
                Role::Assassin => 2,
                _ => 1,
            };
            (
                self.dist(i, j),
                priority,
                if u.reach() == 1 {
                    radius(u.cell, v.cell)
                } else {
                    0
                },
                v.tie,
            )
        });
        targets
    }
    fn aim(&mut self, i: usize, foes: &[usize], occupied: u64) -> Option<usize> {
        if self.model != Model::ClientV4 {
            return self.study_aim(i, foes, occupied);
        }
        let u = &self.units[i];
        let reach = u.reach();
        if u.target
            .is_some_and(|j| foes.contains(&j) && self.dist(i, j) <= reach)
        {
            return None;
        }
        for j in self.nearest(i, foes) {
            if self.dist(i, j) <= reach {
                self.units[i].target = Some(j);
                return None;
            }
            if let Some(step) = route(u.cell, self.units[j].cell, reach, occupied, i >= self.split)
            {
                self.units[i].target = Some(j);
                return Some(step);
            }
        }
        self.units[i].target = None;
        None
    }
    fn queue(&mut self, mut hit: Hit, delay: i32) {
        // Timing and source affect damage even if there is no observer.
        hit.launch = self.now;
        hit.trigger = self.trigger;
        if let Some(q) = self.pending.get_mut((self.now + delay) as usize) {
            q.push(hit);
            if self.model == Model::Calibrated
                && hit.trigger != Trigger::Effect
                && self.units[hit.src]
                    .study
                    .as_ref()
                    .is_some_and(|s| s.transformed)
            {
                let raw = hit.raw * 35 / 100;
                if raw > 0 {
                    q.push(Hit {
                        trigger: hit.trigger,
                        launch: hit.launch,
                        ..Hit::new(hit.src, hit.dst, raw, true)
                    });
                }
            }
        }
    }
    fn begin_tick(&mut self) {
        let t = self.now;
        if self.model == Model::Calibrated {
            self.update_overtime();
        }
        while self.gear_events.last().is_some_and(|ev| ev.tick == t) {
            let event = self.gear_events.pop().unwrap();
            self.equip_recorded(event);
        }
        if self.has_artifacts {
            self.artifact_tick();
        }
        if self.model == Model::Calibrated {
            self.team_tick(t);
            if self.has_augments {
                self.augment_tick(t);
            }
            if !self.summons.is_empty() {
                self.summon_tick(t);
            }
        }
        if self.has_augments && (t == 48 || t % 20 == 0) {
            for u in &mut self.units {
                u.timed_augment(t);
            }
        }
        if self.model == Model::Cadence {
            for u in &mut self.units {
                u.start_study_tick(t);
            }
        }
        if self.model != Model::Calibrated && t > 120 && (t - 121) % 4 == 0 {
            self.ot = 10 * (1 + (t - 121) / 4);
            for u in &mut self.units {
                u.sustain = (100 - self.ot).max(30)
            }
        }
        for pos in 0..self.order.len() {
            let i = self.order[pos];
            let u = &self.units[i];
            if u.hp > 0 && u.recovery <= t {
                self.periodic(i)
            }
        }
        for pos in 0..self.order.len() {
            let i = self.order[pos];
            let u = &mut self.units[i];
            if u.study.is_some() {
                u.item_tick(t);
            }
            if u.hp > 0 {
                if !u.rewind.is_empty() {
                    let mut heal = 0;
                    u.rewind.retain(|&(due, n)| {
                        if t == due {
                            heal += n;
                            false
                        } else {
                            true
                        }
                    });
                    u.heal(heal, t)
                }
                if t % 16 == 0 && u.key == 9 && !u.hero && u.selected() {
                    // Linear missing-health scaling follows the reference hypothesis.
                    u.heal((2 * u.max - u.hp) * 4 / 100, t);
                }
                if let Some(s) = u.study.as_ref().filter(|s| t % 4 == 0 && s.regen > 0) {
                    u.heal((u.max - u.hp) * s.regen / 100, t);
                }
                if u.key == 19 && t == u.heal_next && t <= u.boost_end {
                    u.heal(u.brew(true), t);
                    u.heal_next += 4
                }
                if u.burn_next == t && t <= u.burn {
                    let (src, amount) = u.burn_packet(t);
                    self.pending[t as usize].push(Hit {
                        // Separate burn ticks did not advance the reviewed tank
                        // mana bar. Direct attacks and spells still grant mana.
                        no_mana: self.model == Model::Calibrated,
                        school: School::True,
                        ..Hit::new(src, i, amount, false)
                    });
                    u.burn_next += 4;
                }
            }
            if self.model != Model::Calibrated && t % 8 == 0 && u.hp > 0 && u.wears(Gear::Sunfire) {
                self.sunfire(i);
            }
            let u = &mut self.units[i];
            if u.expires <= t {
                u.shield = u.study.as_ref().map_or(0, |s| {
                    s.reserved
                        + s.benefits.barrier
                        + s.items.temporary
                        + s.items.decaying
                        + s.traits.song_shield
                })
            }
            let was_alive = u.hp > 0;
            if u.fading && u.recovery < t {
                u.hp = (u.hp - round(u.max * 22 / 4)).max(0)
            }
            u.action = if u.hp > 0 {
                "idle"
            } else {
                u.target = None;
                "out"
            };
            if was_alive && u.hp == 0 {
                let side = self.side(i);
                if self.model == Model::Calibrated {
                    self.on_final_death(side, i);
                }
                self.refresh(side)
            }
        }
        // Periodic healing and existing burns read the status at tick start.
        // A new Sunfire application must not reduce this tick's healing only
        // for opponents whose side happened to be visited second.
        if self.model == Model::Calibrated && t % 8 == 0 {
            for pos in 0..self.order.len() {
                let i = self.order[pos];
                if self.units[i].hp > 0
                    && (self.units[i].wears(Gear::Sunfire)
                        || self.units[i].wears(Gear::RadiantSunfire))
                {
                    self.sunfire(i);
                }
            }
        }
    }
    #[cfg(test)]
    fn step(&mut self) {
        self.advance(&mut TickBuffers::default());
    }

    fn advance(&mut self, buffers: &mut TickBuffers) {
        self.now += 1;
        let t = self.now;
        self.begin_tick();
        if self.has_augments && self.model == Model::Calibrated {
            self.hero_tick();
        }
        if self.has_artifacts {
            self.artifact_pulls();
        }
        let TickBuffers {
            living,
            moves,
            impacts,
        } = buffers;
        self.available_into(0, &mut living[0]);
        self.available_into(1, &mut living[1]);
        let mut occupied = self
            .units
            .iter()
            .filter(|u| u.hp > 0)
            .fold(0u64, |b, u| b | (1 << u.cell));
        if t == 1 && self.model == Model::Calibrated {
            self.opening_jumps(living, &mut occupied);
        }
        moves.clear();
        for side in 0..2 {
            let foes = &living[1 - side];
            for pos in 0..self.sides[side].len() {
                let i = self.sides[side][pos];
                if self.units[i].hp <= 0 || self.units[i].recovery > t {
                    continue;
                }
                if self.units[i].study.is_some() {
                    self.units[i].opening_effects(t);
                }
                let u = &self.units[i];
                if matches!(u.key, entities::DUMMY | entities::STATUE) {
                    continue;
                }
                if let Some(amount) = u.pulse_budget(self.model, t) {
                    for &j in foes {
                        if self.dist(i, j) == 1 {
                            self.pending[t as usize].push(Hit {
                                no_mana: self.model == Model::Cadence,
                                remainder: amount.fraction(),
                                ..Hit::new(i, j, amount.whole(), true)
                            })
                        }
                    }
                }
                let u = &mut self.units[i];
                u.recharge(t, self.ot, self.model);
                if u.stun > t
                    || u.action_lock > t
                    || (u.hero && u.study.as_ref().is_some_and(|s| s.form.resting))
                {
                    continue;
                }
                if self.model == Model::Calibrated && self.wait_on_revive(i, foes) {
                    continue;
                }
                if let Some(dest) = self.aim(i, foes, occupied) {
                    if self.movement_due(i) {
                        moves.push((dest, i))
                    }
                    continue;
                }
                let u = &self.units[i];
                if let Some(j) = u.target {
                    if u.ready(t) {
                        self.trigger = Trigger::Cast;
                        self.cast(i, j, foes);
                        self.trigger = Trigger::Effect;
                    } else if u.charge >= 400 {
                        self.trigger = Trigger::Attack;
                        let dst = if self.has_artifacts {
                            self.artifact_target(i, j, foes)
                        } else {
                            j
                        };
                        self.basic(i, dst);
                        self.trigger = Trigger::Effect;
                    }
                }
            }
        }
        if self.model == Model::Cadence {
            for &i in living.iter().flatten() {
                let u = &mut self.units[i];
                if u.regen != 0 && u.stats().role == Role::Caster && u.mana < u.cap {
                    u.gain(u.regen * 25, t);
                }
            }
        }
        self.resolve_moves(moves, occupied);
        let mut hits = std::mem::take(&mut self.pending[t as usize]);
        if !hits.is_empty() {
            self.settle_batch(&mut hits, impacts);
            // Queueing follow-up hits must never overwrite already scheduled
            // effects. Only lend capacity to an unused future slot.
            if let Some(q) = self
                .pending
                .get_mut(t as usize + 1 + usize::from(self.model == Model::Calibrated))
            {
                if q.capacity() == 0 {
                    debug_assert!(hits.is_empty());
                    *q = hits;
                }
            }
        }
        if self.model == Model::Cadence {
            for u in &mut self.units {
                u.end_study_tick(t);
            }
        }
    }
}

#[cfg(test)]
mod geometry_tests;
