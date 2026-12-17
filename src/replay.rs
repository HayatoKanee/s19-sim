//! Verify one trace against the pinned model. A review additionally
//! regenerates every frame, effect and target from the recorded decisions.
//! No catalog, pictures, UI runtime, or policy is needed here.
use crate::{
    game::{Capture, Game},
    season::lobby::{Config, Profile},
};
use serde_json::{json, Value};
use std::io::BufRead;

pub type Error = Box<dyn std::error::Error>;
#[derive(Debug)]
pub struct Verified {
    /// None for the client-v4 comparison profile.
    pub season_profile: Option<Profile>,
    pub header: Value,
    pub result: Value,
}
pub fn header(seed: i64, capture: Capture) -> Value {
    let mut v = json!({"client_build":"Shipping.rls-19.1.0.6110175","patch":"19.1C",
        "patch_basis":"inferred","profile":"s19.1c-roles-v4","schema":"s19sim/4","seed":seed});
    if capture == Capture::Compact {
        v["frames"] = json!(false)
    }
    v
}
fn difference(a: &Value, b: &Value, path: &str) -> Option<String> {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                if p != q {
                    return difference(p, q, &format!("{path}[{i}]"));
                }
            }
            if x.len() != y.len() {
                return Some(format!("{path} length {} vs {}", x.len(), y.len()));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys()) {
                if x.get(k) != y.get(k) {
                    if !x.contains_key(k) || !y.contains_key(k) {
                        return Some(format!("{path}.{k} missing"));
                    }
                    return difference(&x[k], &y[k], &format!("{path}.{k}"));
                }
            }
        }
        _ if a != b => return Some(format!("{path} expected {a}, got {b}")),
        _ => (),
    }
    None
}
pub fn season_header(seed: i64, mode: Capture, cfg: &Config, game: &Game) -> Value {
    // Keep a single version marker in the historical experiment field.
    let mut options = json!(cfg);
    options.as_object_mut().unwrap().remove("profile");
    let mut h = json!({"experiment":cfg.profile,"seed":seed,"options":options,
        "sampled":game.season_draw(),"frames":mode==Capture::Frames});
    if let Some(rows) = game.shared_loot_rows() {
        h["shared_loot_rows"] = json!(rows);
    }
    h
}

/// Retain no rows when checking a file or a pipe.
pub fn verify(input: impl BufRead) -> Result<Verified, Error> {
    read(input, false, |_| Ok(()))
}

/// The callback receives a turn only after checking its captured fields.
/// Do not publish collected rows until this function also validates EOF.
pub fn review(
    input: impl BufRead,
    take: impl FnMut(Value) -> Result<(), Error>,
) -> Result<Verified, Error> {
    read(input, true, take)
}
fn read(
    input: impl BufRead,
    review: bool,
    mut take: impl FnMut(Value) -> Result<(), Error>,
) -> Result<Verified, Error> {
    let mut lines = input.lines();
    let h: Value = serde_json::from_str(
        lines
            .next()
            .ok_or("missing header")??
            .trim_start_matches('\u{feff}'),
    )?;
    let seed = h["seed"].as_i64().ok_or("invalid seed")?;
    let mode = if h["frames"] == false {
        Capture::Compact
    } else {
        Capture::Frames
    };
    let season_profile = h
        .get("experiment")
        .cloned()
        .map(serde_json::from_value)
        .transpose()?;
    let mut game = if let Some(profile) = season_profile {
        let mut options: Config = serde_json::from_value(h["options"].clone())?;
        options.profile = profile;
        let game = Game::season(seed, options.clone())?;
        if let Some(diff) = difference(&h, &season_header(seed, mode, &options, &game), "header") {
            return Err(format!("line 1 {diff}").into());
        }
        game
    } else {
        if header(seed, mode) != h {
            return Err("requires a client v4 s19sim/4 or season-19.1c trace".into());
        }
        Game::new(seed)
    };
    for (index, row) in lines.by_ref().enumerate() {
        let expected: Value = serde_json::from_str(&row?)?;
        let mut actual = if let Some(out) = game.outcome() {
            json!(out)
        } else {
            let ids = expected["samples"]
                .as_array()
                .ok_or("missing samples")?
                .iter()
                .map(|s| {
                    s["action"]
                        .as_u64()
                        .and_then(|x| usize::try_from(x).ok())
                        .ok_or("invalid action")
                })
                .collect::<Result<Vec<_>, _>>()?;
            game.step(&ids, if review { Capture::Review } else { mode })?
                .unwrap()
        };
        // Review-only fields do not exist in the recording contract.
        // A compact source still has its actions and settlements verified.
        let mut extras = vec![];
        if review {
            if let Some(fights) = actual.get_mut("fights").and_then(Value::as_array_mut) {
                for fight in fights {
                    let mut meta = fight.as_array_mut().unwrap().pop().unwrap();
                    let frames = if mode == Capture::Compact {
                        std::mem::replace(&mut fight[4][3], json!([]))
                    } else {
                        Value::Null
                    };
                    meta["frames"] = frames;
                    extras.push(meta);
                }
            }
        }
        if let Some(diff) = difference(&expected, &actual, "trace") {
            return Err(format!("line {} {diff}", index + 2).into());
        }
        if actual.get("placements").is_some() {
            if lines.next().is_some() {
                return Err("trailing rows".into());
            }
            return Ok(Verified {
                season_profile,
                header: h,
                result: actual,
            });
        }
        if review {
            for (i, mut meta) in extras.into_iter().enumerate() {
                let fight = &mut actual["fights"][i];
                let frames = meta.as_object_mut().unwrap().remove("frames").unwrap();
                if mode == Capture::Compact {
                    fight[4][3] = frames;
                }
                let row = fight.as_array_mut().unwrap();
                if row.len() == 5 {
                    row.push(json!([]));
                }
                row.push(meta);
            }
            take(actual)?;
        }
    }
    Err("truncated trace".into())
}
