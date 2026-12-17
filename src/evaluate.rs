//! Offline opening evaluation. The simulation sees only the deployment and seed.
//! Outcome labels are accepted by the scorer only, never by measure or forecast.
mod audit;
mod damage;
mod forecast;
mod metrics;
mod sample;
mod score;
#[cfg(test)]
mod tests;
use crate::cli::Fallible;
use forecast::Frozen;
use sha2::{Digest, Sha256};
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn parse_model(s: &str) -> Checked<Model> {
    match s {
        "client-v4" => Ok(Model::ClientV4),
        "approach" => Ok(Model::Approach),
        "cadence" => Ok(Model::Cadence),
        "calibrated" => Ok(Model::Calibrated),
        _ => Err("expected client-v4, approach, cadence or calibrated".into()),
    }
}
use s19sim::{
    combat::{
        Augment, AugmentHistory, Battle, Gear, GearEvent, InstrumentCoverage, Ledger, Model,
        OpeningChoices, ResultData, Selection, StudyInputs,
    },
    rng::Random,
    rules::{Piece, PVP, RULES},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
};

type Checked<T> = Result<T, Box<dyn std::error::Error>>;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
enum Side {
    Left,
    Right,
}
impl Side {
    fn index(self) -> usize {
        if self == Self::Left {
            0
        } else {
            1
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
enum Split {
    Development,
    Retrospective,
    Prospective,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Item {
    side: Side,
    cell: i32,
    item: Gear,
    #[serde(
        default,
        deserialize_with = "balance",
        skip_serializing_if = "Option::is_none"
    )]
    gold: Option<u32>,
}
fn balance<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    u32::deserialize(d).map(Some)
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Track {
    A,
    B,
}
fn track<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Track>, D::Error> {
    Track::deserialize(d).map(Some)
}

// An absent key means unknown. Explicit null is not a reviewed selection.
fn bias_key<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<usize>, D::Error> {
    usize::deserialize(d).map(Some)
}
fn spotlight<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<i32>, D::Error> {
    i32::deserialize(d).map(Some)
}
fn history<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<AugmentHistory>, D::Error> {
    AugmentHistory::deserialize(d).map(Some)
}
fn inactive<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

fn recorded_component<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Gear>, D::Error> {
    Gear::deserialize(d).map(Some)
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct RecordedGear {
    side: Side,
    cell: i32,
    tick: i32,
    item: Gear,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "recorded_component"
    )]
    replaces: Option<Gear>,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Opening {
    id: String,
    video: String,
    lobby: u32,
    round: String,
    frame: u64,
    split: Split,
    left: Vec<(usize, usize, i32)>,
    right: Vec<(usize, usize, i32)>,
    gear: Vec<Item>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    gear_events: Vec<RecordedGear>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    collab: Option<usize>,
    #[serde(default, skip_serializing_if = "inactive")]
    left_level: u8,
    #[serde(default, skip_serializing_if = "inactive")]
    right_level: u8,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "track"
    )]
    left_true_side: Option<Track>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "track"
    )]
    right_true_side: Option<Track>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "spotlight"
    )]
    left_spotlight: Option<i32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "spotlight"
    )]
    right_spotlight: Option<i32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "spotlight"
    )]
    left_idol: Option<i32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "spotlight"
    )]
    right_idol: Option<i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    left_copies: Vec<i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    right_copies: Vec<i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    left_instruments: Vec<i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    right_instruments: Vec<i32>,
    #[serde(
        default,
        deserialize_with = "bias_key",
        skip_serializing_if = "Option::is_none"
    )]
    left_heart_bias: Option<usize>,
    #[serde(
        default,
        deserialize_with = "bias_key",
        skip_serializing_if = "Option::is_none"
    )]
    right_heart_bias: Option<usize>,
    #[serde(default, skip_serializing_if = "inactive")]
    left_big_solo: bool,
    #[serde(default, skip_serializing_if = "inactive")]
    right_big_solo: bool,
    #[serde(default, skip_serializing_if = "inactive")]
    left_health_db: u8,
    #[serde(default, skip_serializing_if = "inactive")]
    right_health_db: u8,
    #[serde(
        default,
        deserialize_with = "bias_key",
        skip_serializing_if = "Option::is_none"
    )]
    left_second_bias: Option<usize>,
    #[serde(
        default,
        deserialize_with = "bias_key",
        skip_serializing_if = "Option::is_none"
    )]
    right_second_bias: Option<usize>,
    #[serde(default, skip_serializing_if = "inactive")]
    left_heart_guest: bool,
    #[serde(default, skip_serializing_if = "inactive")]
    right_heart_guest: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    left_guest_band: Option<s19sim::combat::Band>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    right_guest_band: Option<s19sim::combat::Band>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    left_band: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    right_band: Vec<u8>,
    // Badge names are evidence for the opening review. No effects are inferred from them.
    augments: Option<[Vec<String>; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    left_augments: Vec<Augment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    right_augments: Vec<Augment>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "history"
    )]
    left_history: Option<AugmentHistory>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "history"
    )]
    right_history: Option<AugmentHistory>,
    review: String,
    limitations: Vec<String>,
}
#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Batch {
    patch: String,
    seeds: u32,
    openings: Vec<Opening>,
}

struct Deployment {
    gear_events: Vec<GearEvent>,
    teams: [Vec<Piece>; 2],
    gear: [Vec<Vec<Gear>>; 2],
    augments: [Vec<Augment>; 2],
    history: [Option<AugmentHistory>; 2],
    gambler_gold: [Vec<u8>; 2],
    instruments: [InstrumentCoverage; 2],
    choices: [OpeningChoices; 2],
    stage: usize,
}

fn prepare(board: &Opening, model: Model) -> Checked<Deployment> {
    let (stage, round) = board.round.split_once('-').ok_or("expected stage-round")?;
    let stage = stage.parse::<usize>()?;
    let round = round.parse::<usize>()?;
    if !(2..=8).contains(&stage)
        || !matches!(round, 1..=3 | 5 | 6)
        || board.round != format!("{stage}-{round}")
    {
        return Err("expected a Standard19 PvP round".into());
    }
    let mut teams = [vec![], vec![]];
    for (side, units) in [&board.left, &board.right].into_iter().enumerate() {
        if units.is_empty() || units.len() > 28 {
            return Err("expected two nonempty teams".into());
        }
        let mut cells = BTreeSet::new();
        for &(key, stars, cell) in units {
            if !(0..28).contains(&cell)
                || !cells.insert(cell)
                || !(1..=4).contains(&stars)
                || RULES.units.get(key).is_none_or(|row| {
                    row.hp[stars - 1] == 0 && !(stars == 4 && model.fourth_sheet(key))
                })
            {
                return Err(format!("invalid piece in {}", board.id).into());
            }
            teams[side].push(Piece(key, stars, cell, vec![]));
        }
    }
    let mut gear = teams.each_ref().map(|team| vec![vec![]; team.len()]);
    let mut gambler_gold = teams.each_ref().map(|team| vec![0; team.len()]);
    for entry in &board.gear {
        let side = entry.side.index();
        let i = teams[side]
            .iter()
            .position(|p| p.2 == entry.cell)
            .ok_or("unoccupied gear cell")?;
        if entry.item.extended() && model != Model::Calibrated {
            return Err("extended item requires the calibrated model".into());
        }
        if entry.item == Gear::ScrollOfTheBeast && !RULES.units[teams[side][i].0].has(26) {
            return Err("beast scroll requires a Heavenscale member".into());
        }
        if entry.item == Gear::Horn
            && (teams[side][i].0 != 34 || (model != Model::Calibrated && teams[side][i].1 != 1))
        {
            return Err("horn needs key 34, legacy profiles require one star".into());
        }
        match (entry.item, entry.gold) {
            (Gear::Gambler, Some(gold)) => gambler_gold[side][i] = gold.min(30) as u8,
            (Gear::Gambler, None) | (_, Some(_)) => {
                return Err("only gambler requires an observed nonnegative gold balance".into())
            }
            _ => (),
        }
        let load = &mut gear[side][i];
        if load.len() == 3 || load.iter().any(|prior| entry.item.conflicts(*prior)) {
            return Err("unsupported duplicate, mixed variants or excess gear".into());
        }
        load.push(entry.item);
    }
    if gear.iter().flatten().any(|g| {
        (g.contains(&Gear::Thief) && g.len() != 3)
            || (g.contains(&Gear::RadiantThief) && (g.len() != 3 || !g.iter().all(|x| x.radiant())))
    }) {
        return Err("supply both observed thief rolls at deployment".into());
    }
    let mut gear_events = Vec::new();
    let mut recorded = std::collections::BTreeMap::new();
    let mut changes = board.gear_events.iter().collect::<Vec<_>>();
    changes.sort_by_key(|change| change.tick);
    for entry in changes {
        if board.split == Split::Prospective || model != Model::Calibrated {
            return Err(
                "observed combat gear changes require a non-prospective calibrated study".into(),
            );
        }
        let side = entry.side.index();
        let i = teams[side]
            .iter()
            .position(|p| p.2 == entry.cell)
            .ok_or("unoccupied opening cell for gear change")?;
        let holder = i + if side == 1 { teams[0].len() } else { 0 };
        let existing = recorded
            .entry(holder)
            .or_insert_with(|| gear[side][i].clone());
        let mut event = GearEvent::new(entry.tick, holder, entry.item)?;
        if let Some(part) = entry.replaces {
            event = event.replacing(part)?;
            let slot = existing
                .iter()
                .position(|&g| g == part)
                .ok_or("component not equipped at this tick")?;
            existing.remove(slot);
        }
        if existing.len() >= 3
            || existing
                .iter()
                .any(|g| entry.item.conflicts(*g) || (entry.item.component() && g.component()))
        {
            return Err("specify a completed recipe, check for conflicting or excess gear".into());
        }
        if entry
            .item
            .group()
            .is_some_and(|id| RULES.units[teams[side][i].0].has(id))
        {
            return Err("holder already has this trait".into());
        }
        existing.push(entry.item);
        gear_events.push(event);
    }
    let instruments = [
        InstrumentCoverage::with_gear(&teams[0], &board.left_instruments, &gear[0])?,
        InstrumentCoverage::with_gear(&teams[1], &board.right_instruments, &gear[1])?,
    ];
    let choices = [
        Selection {
            first: board.left_heart_bias,
            second: board.left_second_bias,
            guest: board.left_heart_guest,
            big_solo: board.left_big_solo,
            health_db: board.left_health_db,
            band: &board.left_band,
        }
        .checked_with_band(&teams[0], &gear[0], model, board.left_guest_band)?
        .modifiers(
            &teams[0],
            &gear[0],
            model,
            board.left_level,
            board.left_spotlight,
        )?
        .with_true_side(
            &teams[0],
            &gear[0],
            model,
            board.left_true_side.map(|s| s == Track::B),
        )?
        .with_collab(board.collab, model)?
        .with_idol(&teams[0], &gear[0], model, board.left_idol)?
        .with_copies(&teams[0], &board.left_copies, model)?,
        Selection {
            first: board.right_heart_bias,
            second: board.right_second_bias,
            guest: board.right_heart_guest,
            big_solo: board.right_big_solo,
            health_db: board.right_health_db,
            band: &board.right_band,
        }
        .checked_with_band(&teams[1], &gear[1], model, board.right_guest_band)?
        .modifiers(
            &teams[1],
            &gear[1],
            model,
            board.right_level,
            board.right_spotlight,
        )?
        .with_true_side(
            &teams[1],
            &gear[1],
            model,
            board.right_true_side.map(|s| s == Track::B),
        )?
        .with_collab(board.collab, model)?
        .with_idol(&teams[1], &gear[1], model, board.right_idol)?
        .with_copies(&teams[1], &board.right_copies, model)?,
    ];
    let augments = [board.left_augments.clone(), board.right_augments.clone()];
    let history = [board.left_history.clone(), board.right_history.clone()];
    for (s, tags) in augments.iter().enumerate() {
        Augment::validate_forms(&teams[s], &gear[s], tags, model, choices[s].has_idol())?;
        if history[s].is_some() && model != Model::Calibrated {
            return Err("augment history requires calibrated".into());
        }
        if board.split == Split::Prospective
            && history[s]
                .as_ref()
                .is_some_and(|h| h.units.iter().any(|u| !u.colors.is_empty()))
        {
            return Err("observed ring colors are only available after combat starts".into());
        }
        history[s]
            .as_ref()
            .unwrap_or(&AugmentHistory::default())
            .check(&teams[s], &gear[s], tags, choices[s], model)?;
        if tags.len() > 3 || tags.iter().collect::<BTreeSet<_>>().len() != tags.len() {
            return Err("expected up to three distinct recorded combat augments per side".into());
        }
    }
    Ok(Deployment {
        gear_events,
        history,
        augments,
        choices,
        teams,
        gear,
        gambler_gold,
        instruments,
        stage,
    })
}

impl Batch {
    fn validate(&self, model: Model) -> Checked<Vec<Deployment>> {
        if self.patch != "19.1C" || self.openings.is_empty() || self.seeds == 0 {
            return Err("expected nonempty 19.1C openings and seeds".into());
        }
        let mut ids = BTreeSet::new();
        let mut cases = BTreeSet::new();
        let mut games = std::collections::BTreeMap::new();
        self.openings
            .iter()
            .map(|o| {
                if o.id.trim().is_empty()
                    || o.review.trim().is_empty()
                    || o.video.trim().is_empty()
                    || o.lobby == 0
                    || !ids.insert(&o.id)
                    || !cases.insert((&o.video, o.lobby, &o.round))
                {
                    return Err("missing or duplicate opening identity / review".into());
                }
                if let Some(prior) = games.insert((&o.video, o.lobby), o.split) {
                    if o.split != prior || o.split == Split::Prospective {
                        return Err("lobby crosses splits or repeats in prospective data".into());
                    }
                }
                if o.limitations.iter().any(|s| s.trim().is_empty()) {
                    return Err("empty review limitation".into());
                }
                if let Some(badges) = &o.augments {
                    for team in badges {
                        if team.iter().any(|s| s.trim().is_empty())
                            || team.iter().collect::<BTreeSet<_>>().len() != team.len()
                        {
                            return Err("empty or duplicate augment name".into());
                        }
                    }
                }
                prepare(o, model)
            })
            .collect()
    }
}

impl Deployment {
    fn battle(&self) -> Battle<'_> {
        Battle {
            left: &self.teams[0],
            right: &self.teams[1],
            perks: [&[], &[]],
            stage: self.stage,
            scale: 100,
            loss: PVP[self.stage],
        }
    }
    fn inputs(&self) -> StudyInputs<'_> {
        StudyInputs {
            gear_events: &self.gear_events,
            gear: [&self.gear[0], &self.gear[1]],
            augments: [&self.augments[0], &self.augments[1]],
            history: self.history.each_ref().map(Option::as_ref),
            gambler_gold: [&self.gambler_gold[0], &self.gambler_gold[1]],
            instruments: self.instruments,
            choices: self.choices,
        }
    }
    fn trace(&self, model: Model, seed: u32) -> (ResultData, Ledger) {
        self.battle()
            .measure(&mut Random::seed(&[seed]), model, self.inputs())
    }
}
fn measure(model: Model, seeds: u32, boards: &[Deployment]) -> Fallible {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for board in boards {
        for seed in 0..seeds {
            let (run, log) = board.trace(model, seed);
            let hits = log.contacts.iter().map(|h| h.compact()).collect::<Vec<_>>();
            serde_json::to_writer(
                &mut out,
                &(run.signed, run.ticks, &run.frames, &log.casts, hits),
            )?;
            writeln!(out)?;
        }
    }
    out.flush()?;
    Ok(())
}
pub(crate) fn run(cmd: &str, args: Vec<String>) -> Fallible {
    match (cmd, args.as_slice()) {
        ("measure" | "sample", [model, input]) => {
            let model = parse_model(model)?;
            let batch: Batch = serde_json::from_slice(&fs::read(input)?)?;
            let boards = batch.validate(model)?;
            if cmd == "sample" {
                sample::run(model, &batch, &boards)
            } else {
                measure(model, batch.seeds, &boards)
            }
        }
        ("verify-damage", [input] | [input, _]) => {
            let seeds = args
                .get(1)
                .map(|x| x.parse::<u32>())
                .transpose()?
                .unwrap_or(128);
            let result = audit::run(&fs::read(input)?, seeds)?;
            println!("{result}");
            Ok(())
        }
        ("explain-damage", [model, input, seed]) => {
            let model = parse_model(model)?;
            let seed = seed.parse::<u32>()?;
            let batch: Batch = serde_json::from_slice(&fs::read(input)?)?;
            if seed >= batch.seeds {
                return Err("seed must be below the number of draws in the batch".into());
            }
            let mut out = io::BufWriter::new(io::stdout().lock());
            for (opening, d) in batch.openings.iter().zip(batch.validate(model)?) {
                let (result, hits) =
                    d.battle()
                        .explain_damage(&mut Random::seed(&[seed]), model, d.inputs());
                let mut detail = serde_json::json!({
                    "id": opening.id, "model": model, "seed": seed,
                    "left": opening.left, "right": opening.right,
                    "signed": result.signed, "ticks": result.ticks, "hits": hits
                });
                if model == Model::Calibrated {
                    let groups = damage::groups(&hits);
                    if !groups.is_empty() {
                        detail["same_tick_casts"] = serde_json::to_value(groups)?;
                    }
                }
                if result.counters.iter().any(|s| *s != Default::default()) {
                    detail["counters"] = serde_json::to_value(result.counters)?;
                }
                if !result.progress.is_empty() {
                    detail["progress"] = serde_json::to_value(&result.progress)?;
                }
                if !result.summons.is_empty() {
                    detail["summons"] = serde_json::to_value(&result.summons)?;
                }
                serde_json::to_writer(&mut out, &detail)?;
                writeln!(out)?;
            }
            out.flush()?;
            Ok(())
        }
        ("branches", [model, input]) => {
            forecast::branches::run(parse_model(model)?, &fs::read(input)?)
        }
        ("forecast", [model, input, output]) => {
            let forecast = Frozen::build(parse_model(model)?, &fs::read(input)?)?;
            let mut bytes = serde_json::to_vec_pretty(&forecast)?;
            bytes.push(b'\n');
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(output)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
            println!("{}", sha(&bytes));
            Ok(())
        }
        ("assess", [forecast, seal, labels]) => {
            let report = score::assess(&fs::read(forecast)?, seal, &fs::read(labels)?)?;
            serde_json::to_writer_pretty(io::stdout().lock(), &report)?;
            println!();
            Ok(())
        }
        _ => Err(concat!(
            "usage: s19sim measure|sample client-v4|approach|cadence|calibrated openings.json",
            " or explain-damage MODEL openings.json seed or verify-damage openings.json [seeds]",
            " or forecast client-v4|approach|cadence|calibrated openings.json new.json",
            " or assess frozen.json SHA256 labels.json"
        )
        .into()),
    }
}
