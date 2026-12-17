//! Fixed expectations from the pinned Python client v4, including its random streams.
use s19sim::{
    combat::{Battle, Frame},
    game::{Capture, Game, Outcome, Policy},
    rng::Random,
    rules::{Piece, RULES},
};
use std::io::Write;
use std::process::{Command, Stdio};

fn board(keys: &[(usize, usize, i32)]) -> Vec<Piece> {
    keys.iter()
        .map(|&(k, z, c)| Piece(k, z, c, vec![]))
        .collect()
}
fn opening<'a>(a: &'a [Piece], b: &'a [Piece]) -> Battle<'a> {
    Battle {
        left: a,
        right: b,
        stage: 2,
        perks: [&[], &[]],
        scale: 100,
        loss: 2,
    }
}
#[test]
fn python_stream() {
    let mut r = Random::named("19/battles");
    assert_eq!(
        std::array::from_fn::<_, 6, _>(|_| r.below(100)),
        [1, 61, 85, 10, 96, 11]
    );
    assert_eq!([r.tie(), r.tie()], [4251445319287432, 2562551320437167]);
}
#[test]
fn all_numeric_profiles_load() {
    assert_eq!(RULES.units.len(), 94);
    for (k, s) in RULES.units.iter().enumerate() {
        assert_eq!(s.key, k);
        assert!(s.hp[0] > 0)
    }
}
#[test]
fn path_attack_flight_and_cast() {
    let a = board(&[(2, 1, 3), (7, 2, 22)]);
    let b = board(&[(4, 2, 3), (19, 1, 0)]);
    let fight = opening(&a, &b);
    let mut rng = Random::named("19/battles");
    let r = fight.run(&mut rng, true);
    assert_eq!((r.signed, r.ticks, r.frames.len()), (-4, 81, 82));
    assert_eq!(r.frames[3][3], Frame(25, 950, 0, 30, 0, 0, "move", 0, 80));
    assert_eq!(r.frames[3][1], Frame(50, 900, 0, 8, 0, 2, "attack", 0, 40));
    assert_eq!(r.frames[4][1].2, 15);
    assert_eq!(
        r.frames[19][0],
        Frame(31, 354, 164, 0, 0, 2, "pulse", 0, 40)
    );
    assert_eq!(r.frames[24][1].6, "bolt");
    assert_eq!(r.summary, vec![(0, 333), (0, 735), (274, 1013), (947, 537)]);
    let mut r2 = Random::named("19/battles");
    let h = fight.run(&mut r2, false);
    assert!(h.frames.is_empty());
    assert_eq!(r.summary, h.summary);
    assert_eq!(r.contributions, h.contributions);
    assert_eq!(rng.word(), r2.word());
}
#[test]
fn movement_study_does_not_change_client() {
    let a = board(&[(20, 1, 2), (25, 1, 21), (7, 2, 22), (9, 1, 23)]);
    let b = board(&[(6, 2, 2), (4, 2, 1), (21, 1, 0)]);
    let fight = opening(&a, &b);
    let mut r = Random::named("0/battles");
    let positions = |row: &[Frame]| row.iter().map(|u| u.0).collect::<Vec<_>>();
    assert_eq!(
        positions(&fight.study_approach(&mut r, true).frames[8]),
        [31, 49, 50, 38, 24, 32, 39]
    );
    assert_eq!(
        positions(&fight.run(&mut Random::named("0/battles"), true).frames[8]),
        [31, 43, 44, 38, 24, 32, 39]
    );
}
#[test]
fn empty_sides() {
    let mut r = Random::named("7/battles");
    let draw = opening(&[], &[]).run(&mut r, true);
    assert_eq!(
        (draw.ticks, draw.signed, draw.draw_loss, draw.frames.len()),
        (0, 0, 2, 1)
    );
    assert_eq!(
        opening(&[], &board(&[(8, 1, 0)])).run(&mut r, false).signed,
        -3
    )
}
#[test]
fn client_episode_and_atomic_validation() {
    let mut g = Game::new(19);
    for _ in 0..8 {
        g.step(&[497], Capture::None).unwrap();
    }
    let before = g.observation(0);
    assert!(g.step(&[0, 0, 0, 0, 0, 0, 0, 999], Capture::None).is_err());
    assert_eq!(g.observation(0), before);
    assert_eq!(
        g.play(Policy::Baseline),
        Outcome {
            placements: [2, 8, 5, 4, 7, 1, 3, 6],
            decisions: 1144,
            rounds: 41,
            capped: 0
        }
    );
}
#[test]
fn sampled_season_trace_round_trip_checks_the_draw_and_rejects_truncation() {
    let binary = env!("CARGO_BIN_EXE_s19sim");
    for mode in ["season-compact", "season-trace"] {
        let log = Command::new(binary)
            .args([mode, "19", "hold", "examples/season-19.1c.json"])
            .output()
            .unwrap();
        assert!(log.status.success());
        let mut replay = Command::new(binary)
            .arg("replay")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = replay.stdin.take().unwrap().write_all(&log.stdout);
        let done = replay.wait_with_output().unwrap();
        assert!(
            done.status.success(),
            "{}",
            String::from_utf8_lossy(&done.stderr)
        );
        let text = String::from_utf8(log.stdout).unwrap();
        assert_eq!(
            text.lines().last().unwrap(),
            String::from_utf8(done.stdout).unwrap().trim()
        );
        let h = text
            .lines()
            .next()
            .unwrap()
            .replace("\"augment_row\":41", "\"augment_row\":42");
        for (line, expected) in [
            (h.as_str(), "line 1 header.sampled.augment_row"),
            (text.lines().next().unwrap(), "truncated trace"),
        ] {
            let mut child = Command::new(binary)
                .arg("replay")
                .stdin(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(line.as_bytes())
                .unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(
                !out.status.success() && String::from_utf8_lossy(&out.stderr).contains(expected)
            );
        }
    }
}

#[test]
fn compact_replay_rejects_edits() {
    let binary = env!("CARGO_BIN_EXE_s19sim");
    let trace = Command::new(binary)
        .args(["compact", "19", "hold"])
        .output()
        .unwrap();
    assert!(trace.status.success());
    let text = String::from_utf8(trace.stdout).unwrap();
    let replay = |s: &str| {
        let mut child = Command::new(binary)
            .arg("replay")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child.stdin.take().unwrap().write_all(s.as_bytes());
        child.wait_with_output().unwrap()
    };
    assert!(replay(&text).status.success());
    let changed = text.replacen("\"hp\":100", "\"hp\":99", 1);
    let error = replay(&changed);
    assert!(!error.status.success());
    assert!(String::from_utf8_lossy(&error.stderr).contains("line 2"));
    assert!(!replay(text.lines().next().unwrap()).status.success());
}
