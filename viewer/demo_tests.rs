//! Keep the public example coupled to the production season engine and exporter.
use super::{art, document, report, Options};
use s19sim::{
    game::{Capture, Game, Policy},
    replay::season_header,
    season::lobby::Config,
};
use serde_json::{json, Value};
use std::io::Write;

fn recording(cfg: Config) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut game = Game::season(19, cfg.clone()).unwrap();
    let capture = Capture::Compact;
    writeln!(buf, "{}", season_header(19, capture, &cfg, &game)).unwrap();
    while !game.done() {
        let actions = game
            .ready()
            .into_iter()
            .map(|i| game.choose(i, Policy::Baseline))
            .collect::<Vec<_>>();
        let row = game.step(&actions, capture).unwrap().unwrap();
        writeln!(buf, "{row}").unwrap();
    }
    writeln!(buf, "{}", json!(game.outcome().unwrap())).unwrap();
    buf
}

#[test]
fn readme_fight_has_the_documented_loadout_target_and_timing() {
    let opts = Options::parse(
        ["match.jsonl", "--out", "replay.html", "--no-art"]
            .into_iter()
            .map(str::to_string),
    )
    .unwrap();
    let trace = recording(
        serde_json::from_str(include_str!("../examples/season-per-seat-v1.json")).unwrap(),
    );
    let mut data = report::read(trace.as_slice(), &opts).unwrap();
    art::populate(&mut data, &opts).unwrap();
    assert_eq!(data["lang"], "en");
    assert_eq!(data["profile"], "Season");
    assert!(data.get("portraits").is_none());
    assert_eq!(data["rounds"].as_array().unwrap().len(), 40);
    assert_eq!(data["result"]["decisions"], 1241);
    assert_eq!(data["seat"], 0);
    let round = &data["rounds"][data["start"].as_u64().unwrap() as usize];
    assert_eq!(round["label"], "4-1");
    let fight = round["fights"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f[0] == 0 || (f[1] == 0 && f[2] == false))
        .unwrap();
    assert_eq!((&fight[0], &fight[1]), (&json!(6), &json!(0)));
    let frames = fight[4][3].as_array().unwrap();
    assert_eq!(frames.len(), 68);
    assert_eq!(fight[4][2][1][0][0], 13); // Ziggs, right side, second actor.
    let actor = 8;
    let info = &fight[6];
    assert_eq!(info["gear"][actor]["inventory"], json!([47, 45, 43]));
    assert_eq!(data["itemRecipes"]["47"], json!([2, 7]));
    assert_eq!(data["languages"]["en"]["items"][47], "Adaptive Helm");
    assert_eq!(frames[14][actor][3], 50);
    assert_eq!(frames[14][actor][8], 50);
    assert_eq!(frames[14][actor][5], 1);
    assert_eq!(frames[15][actor][3], 1);
    assert!(info["casts"]
        .as_array()
        .unwrap()
        .contains(&json!([15, 8, 1])));
    let field = |name: &str| {
        data["damageColumns"]
            .as_array()
            .unwrap()
            .iter()
            .position(|col| col == name)
            .unwrap()
    };
    let pieces = info["damage"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| {
            p[field("source")] == 8
                && p[field("target")] == 1
                && p[field("launched")] == 2
                && p[field("tick")] == 4
        })
        .map(|p| p[field("displayed")].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(pieces, [11, 66]);
    let html = document(&data);
    assert!(html.contains("id=\"studio\"") && html.contains("id=\"frame\""));
    assert!(!html.contains("__REPORT_DATA__") && !html.contains("/*__STUDIO__*/"));
    assert!(!html.contains("data:image/png;base64,"));
}

#[test]
fn shared_orb_traces_still_use_season_gear_and_frames() {
    let trace = recording(Config::tables());
    let data = report::read(trace.as_slice(), &Options::default()).unwrap();
    assert_eq!(data["season"], true);
    assert_eq!(data["profile"], "Season v2");
    let round = &data["rounds"][data["start"].as_u64().unwrap() as usize];
    assert_eq!(round["label"], "4-1");
    let fight = &round["fights"][0];
    assert!(!fight[4][3].as_array().unwrap().is_empty());
    assert!(fight[6]["gear"][0]["inventory"].is_array());
}

#[test]
fn missing_or_reordered_actors_do_not_borrow_equipment() {
    let mut fight = json!([0, -1, false, 0, [0,
        [[[13,2,5,[]],900,0],[[44,1,7,[]],300,0]],[],[],0],
        [], {"gear":[[["bow"],[]],[]],"damage":[]}]);
    let steps = json!([[{"board":[[44,1,9,[6]],[13,2,5,[1]]]}]]);
    report::project_fight(&mut fight, &steps, &art::gear_index());
    assert_eq!(fight[6]["gear"][0], json!({"active":[1],"inventory":[1]}));
    assert_eq!(fight[6]["gear"][1]["inventory"], Value::Array(vec![]));
}
