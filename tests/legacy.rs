//! Canonical hashes from the frozen client-v4 reference, independently
//! recorded before retirement. Covers every decision, fight frame and result.
use s19sim::{
    game::{Capture, Game, Policy},
    replay,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Write;

fn episode(seed: i64, policy: Policy, capture: Capture, mut out: impl Write) {
    let mut game = Game::new(seed);
    writeln!(out, "{}", replay::header(seed, capture)).unwrap();
    while !game.done() {
        let actions = game
            .ready()
            .into_iter()
            .map(|i| game.choose(i, policy))
            .collect::<Vec<_>>();
        let row = game.step(&actions, capture).unwrap().unwrap();
        writeln!(out, "{row}").unwrap();
    }
    writeln!(out, "{}", json!(game.outcome().unwrap())).unwrap();
}
#[test]
fn frozen_episodes_are_frame_identical() {
    let cases: Vec<(String, i64, usize, String)> =
        serde_json::from_str(include_str!("fixtures/episodes-19.1c.json")).unwrap();
    assert_eq!(cases.len(), 17);
    for (name, seed, lines, expected) in cases {
        let policy = match name.as_str() {
            "hold" => Policy::Hold,
            "random" => Policy::Random,
            "baseline" => Policy::Baseline,
            _ => panic!("bad fixture"),
        };
        let mut buf = vec![];
        episode(seed, policy, Capture::Frames, &mut buf);
        assert_eq!(buf.iter().filter(|&&c| c == b'\n').count(), lines);
        assert_eq!(
            format!("{:x}", Sha256::digest(&buf)),
            expected,
            "{seed} {name}"
        );
    }
}
fn checked(buf: &[u8]) -> Vec<Value> {
    let mut fights = vec![];
    replay::review(buf, |row| {
        for f in row["fights"].as_array().unwrap() {
            assert_eq!(
                f[4][3].as_array().unwrap().len(),
                f[4][0].as_u64().unwrap() as usize + 1
            );
            assert_eq!(
                f[6]["maxima"].as_array().unwrap().len(),
                f[4][3].as_array().unwrap().len()
            );
            fights.push(f.clone());
        }
        Ok(())
    })
    .unwrap();
    fights
}
#[test]
fn a_verified_compact_source_regenerates_the_same_frames_and_events() {
    let mut a = vec![];
    let mut b = vec![];
    episode(19, Policy::Baseline, Capture::Compact, &mut a);
    episode(19, Policy::Baseline, Capture::Frames, &mut b);
    let exp = checked(&b);
    assert!(exp
        .iter()
        .any(|f| !f[6]["damage"].as_array().unwrap().is_empty()));
    assert_eq!(checked(&a), exp);
    a.truncate(a.len() - 5);
    assert!(replay::verify(a.as_slice()).is_err());
}
