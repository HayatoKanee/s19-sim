//! Projection of verified decisions. The browser never runs combat or
//! infers attacks from HP deltas. Keep packet columns compact for long games.
use crate::{art, Error, Options};
use s19sim::{
    replay,
    rules::{RECIPES, RULES},
    season::{catalog::CARDS, lobby::Profile, quests::COLLABS},
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    io::BufRead,
};

fn action(id: i64) -> Value {
    let (name, i, j) = match id {
        0 => ("end", -1, -1),
        1 => ("roll", -1, -1),
        2 => ("xp", -1, -1),
        3 => ("lock", -1, -1),
        4..=8 => ("buy", id - 4, -1),
        9..=18 => ("sell_board", id - 9, -1),
        19..=27 => ("sell_bench", id - 19, -1),
        28..=36 => ("field", id - 28, -1),
        37..=46 => ("recall", id - 37, -1),
        47..=136 => ("swap", (id - 47) / 10, (id - 47) % 10),
        137..=416 => ("move", (id - 137) / 28, (id - 137) % 28),
        417..=496 => ("equip", (id - 417) / 10, (id - 417) % 10),
        497..=504 => ("draft", id - 497, -1),
        505..=507 => ("upgrade", id - 505, -1),
        508..=512 => ("draft", id - 500, -1),
        513 => ("collect", -1, -1),
        514..=516 => ("replace", id - 514, -1),
        520..=524 => ("armory", id - 520, -1),
        525 => ("cash", -1, -1),
        526 => ("hold", -1, -1),
        527 => ("flip", -1, -1),
        528..=532 => ("guest", id - 528, -1),
        540..=544 => ("special", id - 540, -1),
        545 => ("skip", -1, -1),
        600..=617 => ("sell_board", id - 590, -1),
        620..=637 => ("recall", id - 610, -1),
        640..=801 => ("swap", (id - 640) / 18, (id - 640) % 18 + 10),
        810..=865 => ("bias", (id - 810) % 28, (id - 810) / 28),
        866 => ("meep", -1, -1),
        867..=950 => ("masterwork", (id - 867) / 3, (id - 867) % 3),
        1000..=19999 => ("use", (id - 1000) / 28, (id - 1000) % 28),
        20000..=20503 => ("move", 10 + (id - 20000) / 28, (id - 20000) % 28),
        21000..=21080 => ("benchmove", (id - 21000) / 9, (id - 21000) % 9),
        21100..=21155 => ("pin", (id - 21100) / 28, (id - 21100) % 28),
        21156 => ("unpin", -1, -1),
        _ => ("other", id, -1),
    };
    json!([name, i, j])
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn index(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}

fn step(mut obs: Value, id: i64) -> Value {
    let mut v = json!({"choices":list(&obs["legal"]).len(),"action":id});
    for k in [
        "gold", "level", "xp", "hp", "streak", "locked", "shop", "board", "bench", "unlocked",
        "pending", "bag", "phase",
    ] {
        v[k] = obs[k].take();
    }
    let season = &obs["season"];
    if !season.is_null() {
        let quests = &season["quests"];
        let totals = &quests["totals"];
        let perks = list(&season["account"]["owned"])
            .iter()
            .map(|k| &CARDS[index(k) - 1].key)
            .collect::<Vec<_>>();
        v["phase"]["perks"] = json!(perks);
        v["instruments"] = json!(list(&v["phase"]["instrument_tiles"])
            .iter()
            .filter(|n| !n.is_null())
            .collect::<Vec<_>>());
        v["season"] = json!({"offer":quests["offer"],"band":quests["band"],"bling":quests["earned"],
            "collab":COLLABS[index(&season["collab"])],"captivated_ticks":totals["captivated_ticks"],
            "cheers":totals["cheers"],"inspirations":totals["inspirations"],"damage43":totals["composer_damage"],
            "armory":season["armory"]["choices"],"bias":season["selectors"]["bias"]});
        v["bag"] = season["bag"].clone();
        for zone in ["board", "bench"] {
            for (unit, holder) in v[zone]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .zip(list(&season[zone]))
            {
                unit[3] = holder["items"].clone();
            }
        }
    }
    v
}

const COLUMNS: &[&str] = &[
    "tick",
    "launched",
    "source",
    "target",
    "trigger",
    "school",
    "displayed",
    "hp_lost",
    "absorbed",
    "critical",
    "before_defense",
    "effective_resistance",
    "durability_pct",
    "flat_block",
    "deferred",
    "transferred",
    "overkill",
    "before_defense_fraction_1e6",
    "trait_bonus_fraction_1e4",
    "resistance",
    "reduction_pct",
    "penetration_pct",
];

pub(super) fn project_fight(fight: &mut Value, steps: &Value, gear: &HashMap<String, u16>) {
    let mut meta = fight[6].take();
    let mut kits = Vec::new();
    for side in 0..2 {
        let seat = &fight[side];
        let source = seat.as_u64().and_then(|i| list(&steps[i as usize]).last());
        for (n, unit) in list(&fight[4][1 + side]).iter().enumerate() {
            let piece = &unit[0];
            // Never attach a holder to an unrelated summon or neutral.
            let inventory = source
                .and_then(|s| {
                    list(&s["board"])
                        .iter()
                        .find(|p| p[0] == piece[0] && p[2] == piece[2])
                })
                .map_or(&piece[3], |p| &p[3]);
            let mut active = Vec::new();
            for token in list(&meta["gear"][side][n]) {
                if let Some(k) = token.as_str().and_then(|name| gear.get(name)) {
                    active.push(json!(k))
                } else {
                    active.push(token.clone())
                }
            }
            kits.push(json!({"inventory":inventory,"active":active}));
        }
    }
    meta["gear"] = json!(kits);
    let packets = meta["damage"].take();
    meta["damage"] = Value::Array(
        list(&packets)
            .iter()
            .map(|p| {
                Value::Array(
                    COLUMNS
                        .iter()
                        .map(|&k| p.get(k).cloned().unwrap_or(json!(0)))
                        .collect(),
                )
            })
            .collect(),
    );
    fight[6] = meta;
}

fn select(rounds: &[Value], options: &Options) -> Result<(usize, usize), Error> {
    let seat = options.seat.unwrap_or(0);
    let at = if let Some(label) = &options.round {
        rounds
            .iter()
            .position(|r| r["label"] == *label)
            .ok_or("round not present in this recording")?
    } else {
        let visible =
            |r: &Value| !list(&r["steps"][seat]).is_empty() && !list(&r["fights"]).is_empty();
        rounds
            .iter()
            .position(|r| r["label"] == "4-1" && visible(r))
            .or_else(|| rounds.iter().position(|r| r["kind"] == "pvp" && visible(r)))
            .or_else(|| rounds.iter().position(visible))
            .unwrap_or(0)
    };
    let steps = list(&rounds[at]["steps"]);
    if !list(&steps[seat]).is_empty() {
        return Ok((at, seat));
    }
    if options.seat.is_some() {
        return Err("seat not active in this round".into());
    }
    Ok((
        at,
        steps
            .iter()
            .position(|s| !list(s).is_empty())
            .ok_or("no active players")?,
    ))
}

pub fn read(input: impl BufRead, options: &Options) -> Result<Value, Error> {
    let mut actions = BTreeMap::new();
    let gear = art::gear_index();
    let mut rounds: Vec<Value> = Vec::new();
    let trace = replay::review(input, |mut row| {
        for sample in row["samples"].as_array_mut().ok_or("missing decisions")? {
            let obs = sample["observation"].take();
            if rounds.last().is_none_or(|r| r["label"] != obs["round"]) {
                rounds.push(json!({"label":obs["round"],"kind":obs["phase"]["kind"],
                    "steps":[[],[],[],[],[],[],[],[]],"order":[],"fights":[],"settlement":[]}));
            }
            let round = rounds.last_mut().unwrap();
            let seat = index(&obs["seat"]);
            let id = sample["action"].as_i64().unwrap();
            actions.entry(id).or_insert_with(|| action(id));
            if round["kind"] == "draft" {
                round["order"].as_array_mut().unwrap().push(json!(seat));
            }
            round["steps"][seat]
                .as_array_mut()
                .unwrap()
                .push(step(obs, id));
        }
        if row.get("settlement").is_some() {
            let r = rounds.last_mut().ok_or("settlement without actions")?;
            for fight in row["fights"].as_array_mut().unwrap() {
                project_fight(fight, &r["steps"], &gear);
            }
            r["fights"] = row["fights"].take();
            r["settlement"] = row["settlement"].take();
        }
        Ok(())
    })?;
    if rounds.is_empty() {
        return Err("recording has no decisions".into());
    }
    let (start, seat) = select(&rounds, options)?;
    let profile = match trace.season_profile {
        Some(Profile::SharedOrbsV2) => "Season v2",
        Some(Profile::PerSeatV1) => "Season",
        None => "Client v4",
    };
    let units = &RULES.units;
    let stats = units
        .iter()
        .map(|s| json!([s.hp, s.ad, s.speed, s.armor, s.resist, s.reach, s.start, s.cap]))
        .collect::<Vec<_>>();
    let groups = (0..27)
        .map(|i| {
            units
                .iter()
                .filter(|s| s.has(i))
                .map(|s| s.key)
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let mut data = json!({"profile":profile,"patch":"19.1C","season":trace.season_profile.is_some(),
        "seed":trace.header["seed"].to_string(),"start":start,"seat":seat,"lang":options.lang,"result":trace.result,
        "actions":actions,"damageColumns":COLUMNS,"tactical":true,"fullMatch":true,"ticksPerSecond":4,"overtime":120,
        "baseStats":stats,"cost":units.iter().map(|s|s.cost).collect::<Vec<_>>(),
        "roles":units.iter().map(|s|format!("{:?}",s.role)).collect::<Vec<_>>(),
        "groups":groups,"recipes":RECIPES,"xp":[0,2,2,6,10,20,36,60,68,68]});
    data["itemRecipes"] = json!(s19sim::season::items::ITEMS
        .iter()
        .filter_map(|row| row.recipe.map(|parts| (row.id, parts)))
        .collect::<BTreeMap<_, _>>());
    data["rounds"] = Value::Array(rounds);
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actions_keep_distinct_item_namespaces() {
        for (n, fields) in [
            (417, ("equip", 0, 0)),
            (1000, ("use", 0, 0)),
            (508, ("draft", 8, -1)),
            (640, ("swap", 0, 10)),
            (20028, ("move", 11, 0)),
            (21155, ("pin", 1, 27)),
        ] {
            assert_eq!(action(n), json!(fields))
        }
    }
    #[test]
    fn opening_honors_active_seats() {
        let rounds = [
            json!({"label":"1-1","kind":"encounter","steps":[[1],[2]],"fights":[]}),
            json!({"label":"4-1","kind":"pvp","steps":[[],[2]],"fights":[[]]}),
        ];
        let mut options = Options {
            round: Some("4-1".to_string()),
            ..Default::default()
        };
        assert_eq!(select(&rounds, &options).unwrap(), (1, 1));
        options.seat = Some(0);
        assert!(select(&rounds, &options).is_err());
    }
}
