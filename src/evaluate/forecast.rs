pub(super) mod branches;
use super::*;
use s19sim::combat::{Contact, Trigger};
use std::collections::BTreeMap;

const TICK_MS: i32 = 250;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub(super) enum Outcome {
    Left,
    Right,
    Draw,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Frozen {
    pub schema: String,
    pub input_sha256: String,
    pub model: Model,
    pub inputs: Batch,
    pub predictions: Vec<Prediction>,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Prediction {
    pub id: String,
    pub winner: Option<Outcome>,
    pub votes: BTreeMap<Outcome, u32>,
    pub units: Vec<UnitForecast>,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct UnitForecast {
    pub side: Side,
    pub cell: i32,
    pub positions: [Option<usize>; 4],
    pub attack: Action,
    pub cast: Action,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Action {
    pub available: u32,
    pub median_ms: Option<f64>,
    pub aim: Option<i32>,
    pub recipients: Vec<Recipient>,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Recipient {
    pub cell: i32,
    pub votes: u32,
    pub single: u32,
    pub display: Option<f64>,
    pub contact_ms: Option<f64>,
}

#[derive(Default)]
struct Wave {
    arrivals: Vec<i32>,
    single: Vec<(i32, bool)>,
}
#[derive(Default)]
struct ActionVotes {
    launches: Vec<i32>,
    aims: BTreeMap<i32, u32>,
    waves: BTreeMap<i32, Wave>,
}
#[derive(Default)]
struct UnitVotes {
    cells: [BTreeMap<Option<usize>, u32>; 4],
    casts: ActionVotes,
    attacks: ActionVotes,
}

fn median(values: &mut [i32]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    Some((f64::from(values[(values.len() - 1) / 2]) + f64::from(values[values.len() / 2])) / 2.0)
}
fn majority<T: Ord + Copy>(votes: &BTreeMap<T, u32>, seeds: u32) -> Option<T> {
    votes
        .iter()
        .find_map(|(&who, &n)| (n > seeds / 2).then_some(who))
}
fn mode(votes: &BTreeMap<Option<usize>, u32>) -> Option<usize> {
    let highest = *votes.values().max()?;
    let mut winners = votes.iter().filter(|(_, n)| **n == highest);
    let (&cell, _) = winners.next()?;
    if winners.next().is_some() {
        None
    } else {
        cell
    }
}

impl ActionVotes {
    fn launch(&mut self, tick: i32, target: i32) {
        self.launches.push(tick * TICK_MS);
        *self.aims.entry(target).or_default() += 1;
    }
    fn record(&mut self, cell: i32, first: &Contact, single: bool) {
        let w = self.waves.entry(cell).or_default();
        w.arrivals.push(first.tick * TICK_MS);
        if single {
            w.single.push((first.displayed, first.critical));
        }
    }
    fn summary(mut self, seeds: u32) -> Action {
        let available = self.launches.len() as u32;
        let median_ms = if u64::from(available) * 5 >= u64::from(seeds) * 4 {
            median(&mut self.launches)
        } else {
            None
        };
        let recipients = self
            .waves
            .into_iter()
            .map(|(cell, mut w)| {
                let votes = w.arrivals.len() as u32;
                let single = w.single.len() as u32;
                let display = if single > seeds / 2 {
                    median(&mut w.single.into_iter().map(|(n, _)| n).collect::<Vec<_>>())
                } else {
                    None
                };
                let contact_ms = if votes > seeds / 2 {
                    median(&mut w.arrivals)
                } else {
                    None
                };
                Recipient {
                    cell,
                    votes,
                    single,
                    display,
                    contact_ms,
                }
            })
            .collect();
        Action {
            available,
            median_ms,
            aim: majority(&self.aims, seeds),
            recipients,
        }
    }
}

// Keep launches independent of the contact log. A cancelled launch must
// never let a later successful hit replace the missed first wave.
fn accumulate(actors: &mut [UnitVotes], slots: &[(Side, i32)], run: &ResultData, log: &Ledger) {
    let mut first = vec![[None; 2]; actors.len()];
    for (i, v) in actors.iter_mut().enumerate() {
        for (index, tick) in [2, 4, 6, 8].into_iter().enumerate() {
            let value = run
                .frames
                .get(tick)
                .and_then(|f| (f[i].1 > 0).then_some(f[i].0));
            *v.cells[index].entry(value).or_default() += 1;
        }
    }
    for &(tick, i, j) in &log.attacks {
        if i < actors.len() && first[i][0].is_none() {
            first[i][0] = Some(tick);
            if let Some((_, cell)) = slots.get(j) {
                actors[i].attacks.launch(tick, *cell);
            } else {
                actors[i].attacks.launches.push(tick * TICK_MS);
            }
        }
    }
    for &(tick, i, j) in &log.casts {
        if i < actors.len() && first[i][1].is_none() {
            first[i][1] = Some(tick);
            if let Some(target) = usize::try_from(j).ok().filter(|&k| k < slots.len()) {
                actors[i].casts.launch(tick, slots[target].1);
            } else {
                actors[i].casts.launches.push(tick * TICK_MS);
            }
        }
    }
    let mut arrival = vec![[None; 2]; actors.len()];
    let mut waves = BTreeMap::new();
    for hit in &log.contacts {
        let i = hit.source;
        if i >= actors.len() {
            continue;
        }
        let channel = match hit.trigger {
            Trigger::Effect => continue,
            Trigger::Cast => 1,
            Trigger::Attack => 0,
        };
        if first[i][channel] != Some(hit.launched)
            || *arrival[i][channel].get_or_insert(hit.tick) != hit.tick
        {
            continue;
        }
        // No ordinary opening hex is assigned to a battle-only recipient.
        // Keep its wave time but never substitute a later contact.
        if hit.target >= slots.len() {
            continue;
        }
        // Multiple packets at the same time can still hit the right
        // recipient. None can serve as a uniquely comparable amount.
        waves
            .entry((i, channel, hit.target))
            .and_modify(|row: &mut (&Contact, bool)| row.1 = false)
            .or_insert((hit, true));
    }
    for ((i, channel, j), (hit, single)) in waves {
        let action = if channel == 1 {
            &mut actors[i].casts
        } else {
            &mut actors[i].attacks
        };
        action.record(slots[j].1, hit, single);
    }
}

struct Votes {
    slots: Vec<(Side, i32)>,
    totals: Vec<UnitVotes>,
    votes: BTreeMap<Outcome, u32>,
}
fn collect(board: &Deployment, model: Model, seeds: u32) -> Votes {
    let slots: Vec<_> = [Side::Left, Side::Right]
        .into_iter()
        .flat_map(|s| board.teams[s.index()].iter().map(move |p| (s, p.2)))
        .collect();
    let mut totals: Vec<_> = (0..slots.len()).map(|_| UnitVotes::default()).collect();
    let mut votes = BTreeMap::new();
    for seed in 0..seeds {
        let (trace, log) = board.trace(model, seed);
        let outcome = match trace.signed.cmp(&0) {
            std::cmp::Ordering::Greater => Outcome::Left,
            std::cmp::Ordering::Less => Outcome::Right,
            std::cmp::Ordering::Equal => Outcome::Draw,
        };
        *votes.entry(outcome).or_default() += 1;
        accumulate(&mut totals, &slots, &trace, &log);
    }
    Votes {
        slots,
        totals,
        votes,
    }
}
pub(super) fn predict(board: &Deployment, id: &str, model: Model, seeds: u32) -> Prediction {
    let Votes {
        slots,
        totals,
        votes,
    } = collect(board, model, seeds);
    let units = slots
        .into_iter()
        .zip(totals)
        .map(|((side, cell), v)| UnitForecast {
            side,
            cell,
            positions: v.cells.each_ref().map(mode),
            attack: v.attacks.summary(seeds),
            cast: v.casts.summary(seeds),
        })
        .collect();
    Prediction {
        id: id.to_owned(),
        winner: majority(&votes, seeds),
        votes,
        units,
    }
}

impl Frozen {
    pub fn build(model: Model, bytes: &[u8]) -> Checked<Self> {
        let inputs: Batch = serde_json::from_slice(bytes)?;
        let boards = inputs.validate(model)?;
        let predictions = inputs
            .openings
            .iter()
            .zip(&boards)
            .map(|(o, b)| predict(b, &o.id, model, inputs.seeds))
            .collect();
        Ok(Self {
            schema: "s19sim-forecast/1".into(),
            input_sha256: sha(bytes),
            model,
            inputs,
            predictions,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use s19sim::combat::Frame;

    #[test]
    fn coverage_and_majority_use_all_seeds() {
        let mut v = ActionVotes::default();
        for j in [1, 1, 1, 1, 1, 2, 2, 2] {
            v.launch(4, j);
        }
        let x = v.summary(10);
        assert_eq!(x.median_ms, Some(1000.));
        assert_eq!(x.aim, None);
        let mut v = ActionVotes::default();
        for j in [1, 1, 1, 1, 1, 1, 2] {
            v.launch(4, j);
        }
        let x = v.summary(10);
        assert_eq!(x.aim, Some(1));
        assert_eq!(x.median_ms, None);
        let votes = BTreeMap::from([(Outcome::Left, 5), (Outcome::Draw, 2), (Outcome::Right, 3)]);
        assert_eq!(majority(&votes, 10), None);
        let cells = BTreeMap::from([(Some(0), 4), (Some(1), 4), (None, 2)]);
        assert_eq!(mode(&cells), None);
        assert_eq!(median(&mut [2500, 1000, 1500, 1750]), Some(1625.));
    }

    #[test]
    fn preserve_first_launch_and_exclude_multi_packet_amounts() {
        let slots = [(Side::Left, 2), (Side::Right, 3), (Side::Right, 4)];
        let mut actors: Vec<_> = (0..slots.len()).map(|_| UnitVotes::default()).collect();
        let run = ResultData {
            counters: Default::default(),
            summons: vec![],
            progress: vec![],
            signed: 0,
            ticks: 9,
            frames: vec![vec![Frame(0, 1, 0, 0, 0, -1, "idle", 0, 0); 3]; 10],
            summary: vec![],
            contributions: vec![],
            draw_loss: 0,
        };
        let hit = |launched, tick, target, trigger| Contact {
            critical: false,
            launched,
            tick,
            source: 0,
            target,
            trigger,
            displayed: 10,
            absorbed: 0,
            hp_lost: 10,
            overkill: 0,
        };
        let log = Ledger {
            maxima: None,
            damage: None,
            attacks: vec![(1, 0, 1), (3, 0, 2)],
            casts: vec![(4, 0, 1)],
            contacts: vec![
                hit(3, 4, 2, Trigger::Attack),
                hit(4, 5, 2, Trigger::Cast),
                hit(4, 5, 2, Trigger::Cast),
                hit(4, 6, 1, Trigger::Cast),
            ],
        };
        accumulate(&mut actors, &slots, &run, &log);
        let a = actors.into_iter().next().unwrap();
        let basic = a.attacks.summary(1);
        assert_eq!(basic.aim, Some(3));
        assert!(basic.recipients.is_empty());
        let first = a.casts.summary(1);
        assert_eq!(first.aim, Some(3));
        assert_eq!(first.recipients.len(), 1);
        let r = &first.recipients[0];
        assert_eq!(r.cell, 4);
        assert_eq!(r.contact_ms, Some(1250.));
        assert_eq!(r.single, 0);
        assert_eq!(r.display, None);
    }
}
