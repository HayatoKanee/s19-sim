//! File digests recorded with the unmodified 9a51423 CLI before the switch
//! to shared base bundles. Do not derive the expectations from the new engine.
use s19sim::{
    game::{Capture, Game},
    replay::{season_header, verify},
    season::lobby::Config,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn frozen_season_files_reproduce_and_verify_under_the_original_profile() {
    let tables = include_str!("../examples/season-per-seat-v1.json");
    let partial = r#"{"profile":"season-19.1c","loot_rows":[null,109,87,null]}"#;
    for (mode, seed, options, hash) in [
        (
            "season-compact",
            "19",
            tables,
            "43653cbb2a7f136e37f11a00376fbd0b20b993f270dc203410e2713c1582d934",
        ),
        (
            "season-trace",
            "19",
            tables,
            "a37f1c3ea785673a8d998065ef06a737eb9dada0db4af4ef2814b906dd75e0f6",
        ),
        (
            "season-trace",
            "33",
            partial,
            "60755cc2c2c5df30bc54d1f639600106cf1c48ebb3302a5da4e5ecfb854ed741",
        ),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_s19sim"))
            .args([mode, seed, "baseline", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(options.as_bytes())
            .unwrap();
        let trace = child.wait_with_output().unwrap();
        assert!(trace.status.success());
        assert_eq!(
            format!("{:x}", Sha256::digest(&trace.stdout)),
            hash,
            "{mode} {seed}"
        );
        let checked = verify(trace.stdout.as_slice()).unwrap();
        assert_eq!(checked.header["experiment"], "season-19.1c");
        assert!(checked.header.get("shared_loot_rows").is_none());
    }
}

#[test]
fn replay_recomputes_shared_rows_and_rejects_unknown_or_conflicting_versions() {
    let cfg = Config::tables();
    let game = Game::season(19, cfg.clone()).unwrap();
    let h = season_header(19, Capture::Compact, &cfg, &game);
    assert_eq!(h["experiment"], "season-19.1c-v2");
    assert_eq!(h["options"]["loot_rows"], json!([]));
    assert_eq!(h["shared_loot_rows"], json!([74, 109, 87, 103]));
    let error = |header: &Value| {
        verify(header.to_string().as_bytes())
            .unwrap_err()
            .to_string()
    };
    assert_eq!(error(&h), "truncated trace");
    let mut changed = h.clone();
    changed["shared_loot_rows"][0] = json!(72);
    assert!(error(&changed).contains("header.shared_loot_rows[0]"));
    let mut missing = h.clone();
    missing.as_object_mut().unwrap().remove("shared_loot_rows");
    assert!(error(&missing).contains("header.shared_loot_rows missing"));
    let mut conflict = h.clone();
    conflict["options"]["profile"] = json!("season-19.1c");
    assert!(error(&conflict).contains("header.options.profile"));
    let mut version = h;
    version["experiment"] = json!("season-19.1c");
    assert!(error(&version).contains("header.shared_loot_rows"));
    version["experiment"] = json!("season-19.1c-v999");
    assert!(error(&version).contains("unknown variant"));
}
