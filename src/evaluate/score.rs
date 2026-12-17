//! Join observations to already frozen estimates by stable opening cell.
//! Unreviewed observations are absent. A missing prediction stays in the count.
use super::{
    forecast::{Action, Outcome, Prediction},
    metrics::Metrics,
    *,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Labels {
    patch: String,
    cases: Vec<Observed>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    id: String,
    note: String,
    winner: Option<Outcome>,
    units: Vec<Reading>,
    // New omissions discovered after locking are reported, never edited
    // into the prediction or silently dropped from the prospective pool.
    #[serde(default)]
    post_review: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reading {
    side: Side,
    cell: i32,
    positions: [Option<usize>; 4],
    reset_ms: Option<[u32; 2]>,
    attack: Option<ObservedAction>,
    cast: Option<ObservedAction>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ObservedAction {
    aim: Option<i32>,
    hit: Option<Hit>,
    evidence: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hit {
    target: i32,
    ms: u32,
    display: Option<u32>,
    isolated: bool,
}

fn opponent(board: &Opening, side: Side, target: i32) -> bool {
    let other = if side == Side::Left {
        &board.right
    } else {
        &board.left
    };
    other.iter().any(|r| r.2 == target)
}

impl Observed {
    fn check(&self, o: &Opening) -> Fallible {
        if self.note.trim().is_empty() || self.post_review.iter().any(|s| s.trim().is_empty()) {
            return Err("expected observation notes".into());
        }
        let mut units = BTreeSet::new();
        let mut occupancy: [BTreeSet<usize>; 4] = Default::default();
        for r in &self.units {
            let team = if r.side == Side::Left {
                &o.left
            } else {
                &o.right
            };
            if !units.insert((r.side, r.cell)) || !team.iter().any(|p| p.2 == r.cell) {
                return Err("duplicate or unrecognized opening slot".into());
            }
            for (i, cell) in r.positions.iter().enumerate() {
                if let Some(z) = cell {
                    if *z >= 56 || !occupancy[i].insert(*z) {
                        return Err("invalid or duplicate observed hex".into());
                    }
                }
            }
            if let Some([a, b]) = r.reset_ms {
                if a >= b || b - a > 200 {
                    return Err("expected a visible reset bracket of 1..200 ms".into());
                }
            }
            for (is_cast, row) in [(false, &r.attack), (true, &r.cast)] {
                let Some(action) = row else { continue };
                if action.evidence.trim().is_empty()
                    || (action.aim.is_none() && action.hit.is_none())
                    || action
                        .aim
                        .is_some_and(|target| !opponent(o, r.side, target))
                {
                    return Err("invalid target or missing evidence".into());
                }
                if let Some(h) = &action.hit {
                    if h.ms == 0
                        || h.display == Some(0)
                        || !opponent(o, r.side, h.target)
                        || (h.isolated && h.display.is_none())
                        || (is_cast && r.reset_ms.is_some_and(|[a, _]| h.ms < a))
                    {
                        return Err("invalid first-wave label".into());
                    }
                }
            }
        }
        Ok(())
    }
}

fn compare_action(
    m: &mut Metrics,
    obs: &ObservedAction,
    pred: &Action,
    cast: bool,
    seeds: u32,
) -> Value {
    if let Some(aim) = obs.aim {
        m.aims.add(aim, pred.aim);
        if cast {
            m.casts.add(aim, pred.aim)
        } else {
            m.attacks.add(aim, pred.aim)
        }
    }
    let mut result = json!({"observed_aim":obs.aim,"predicted_aim":pred.aim});
    if let Some(h) = &obs.hit {
        let wave = pred.recipients.iter().find(|w| w.cell == h.target);
        let hit = wave.is_some_and(|w| w.votes > seeds / 2);
        m.recipients.add(true, Some(hit));
        let arrival = wave.and_then(|w| w.contact_ms);
        m.impact_time.add(arrival.map(|t| t - f64::from(h.ms)));
        let display = wave.and_then(|w| w.display);
        if let Some(amount) = h.display {
            let obs = f64::from(amount);
            let error = display.map(|x| 100. * (x - obs) / obs);
            m.displays.add(error);
            if h.isolated {
                m.isolated.add(error);
            }
        }
        result["first_wave"] = json!({
            "target":h.target,"recipient_majority":hit,"single_seeds":wave.map_or(0,|w|w.single),
            "observed_ms":h.ms,"predicted_ms":arrival,"observed_display":h.display,
            "predicted_display":display,"isolated":h.isolated,
        });
    }
    result
}

fn compare(m: &mut Metrics, obs: &Observed, pred: &Prediction, seeds: u32) -> Value {
    m.openings += 1;
    m.slots += pred.units.len() as u32;
    if let Some(expected) = obs.winner {
        m.wins.add(expected, pred.winner);
    }
    let mut units = Vec::new();
    for r in &obs.units {
        let u = pred
            .units
            .iter()
            .find(|u| (u.side, u.cell) == (r.side, r.cell))
            .unwrap();
        let origin = if r.side == Side::Left {
            28 + r.cell
        } else {
            27 - r.cell
        } as usize;
        let mover = r.positions.iter().flatten().any(|&pos| pos != origin);
        for (i, value) in r.positions.iter().enumerate() {
            if let Some(z) = *value {
                m.positions.add(z, u.positions[i]);
                if mover {
                    m.movers.add(z, u.positions[i]);
                }
                if i == 3 {
                    m.endpoint.add(z, u.positions[i]);
                }
            }
        }
        if r.positions.iter().all(Option::is_some) {
            let resolved = u.positions.iter().all(Option::is_some);
            let correct = resolved.then_some(r.positions == u.positions);
            m.full_routes.add(true, correct);
            if mover {
                m.moving_routes.add(true, correct);
            }
        }
        let mut details =
            json!({"side":r.side,"cell":r.cell,"observed":r.positions,"predicted":u.positions});
        if let Some([a, b]) = r.reset_ms {
            let midpoint = (f64::from(a) + f64::from(b)) / 2.;
            let err = u.cast.median_ms.map(|p| p - midpoint);
            m.resets.add(err);
            details["reset"] = json!({"ms":midpoint,"predicted_ms":u.cast.median_ms,"error_ms":err,"available":u.cast.available});
        }
        if let Some(action) = &r.attack {
            details["attack"] = compare_action(m, action, &u.attack, false, seeds);
        }
        if let Some(action) = &r.cast {
            details["cast"] = compare_action(m, action, &u.cast, true, seeds);
        }
        units.push(details);
    }
    json!({"id":obs.id,"observed_winner":obs.winner,"predicted_winner":pred.winner,
           "units":units,"post_review":obs.post_review})
}

fn cohort(board: &Opening) -> &'static str {
    match board.split {
        Split::Development => "development",
        Split::Retrospective => "retrospective",
        Split::Prospective if board.augments.is_some() && board.limitations.is_empty() => {
            "prospective_complete"
        }
        Split::Prospective => "prospective_limited",
    }
}

pub(super) fn assess(bytes: &[u8], seal: &str, observations: &[u8]) -> Checked<Value> {
    if sha(bytes) != seal.to_ascii_lowercase() {
        return Err("forecast seal mismatch".into());
    }
    let f: Frozen = serde_json::from_slice(bytes)?;
    let inputs = &f.inputs;
    let boards = inputs.validate(f.model)?;
    if f.schema != "s19sim-forecast/1" || inputs.openings.len() != f.predictions.len() {
        return Err("invalid forecast".into());
    }
    let labels: Labels = serde_json::from_slice(observations)?;
    let recorded: BTreeMap<_, _> = labels.cases.iter().map(|c| (&c.id, c)).collect();
    if labels.patch != inputs.patch
        || recorded.len() != labels.cases.len()
        || labels.cases.len() != inputs.openings.len()
    {
        return Err("expected one observation record per opening on the same patch".into());
    }
    let mut groups = BTreeMap::<_, Metrics>::new();
    let mut cases = Vec::new();
    for ((o, board), p) in inputs.openings.iter().zip(&boards).zip(&f.predictions) {
        if o.id != p.id
            || board.teams.iter().map(Vec::len).sum::<usize>() != p.units.len()
            || board
                .teams
                .iter()
                .enumerate()
                .flat_map(|(i, t)| t.iter().map(move |piece| (i, piece.2)))
                .ne(p.units.iter().map(|u| (u.side.index(), u.cell)))
        {
            return Err("predicted row does not match deployment".into());
        }
        let observed = recorded.get(&o.id).ok_or("missing observation id")?;
        observed.check(o)?;
        let group = cohort(o);
        let mut details = compare(groups.entry(group).or_default(), observed, p, inputs.seeds);
        details["cohort"] = json!(group);
        details["limitations"] = json!(o.limitations);
        cases.push(details);
    }
    let mut results = BTreeMap::new();
    for (key, m) in groups {
        let mut summary = m.report();
        let issues = cases
            .iter()
            .filter(|row| {
                row["cohort"] == key && row["post_review"].as_array().is_some_and(|v| !v.is_empty())
            })
            .count();
        summary["post_review_issues"] = json!(issues);
        if key != "prospective_complete" || issues > 0 {
            summary["winner"]["observed_threshold_met"] = Value::Null;
        }
        results.insert(key, summary);
    }
    Ok(
        json!({"patch":inputs.patch,"model":f.model,"seeds_per_opening":inputs.seeds,
        "input_sha256":f.input_sha256,"forecast_sha256":seal,"observations_sha256":sha(observations),
        "scope":"Descriptive opening-level evidence only. No seed, recipient or display proxy is an independent winner, aim or isolated hit.",
        "cohorts":results,"cases":cases}),
    )
}
