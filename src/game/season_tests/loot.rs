use super::*;
use crate::season::{lobby::Profile, odds::Reward};

#[test]
fn the_lobby_shares_a_bundle_but_seats_open_their_own_orbs() {
    let config = Config::tables();
    let mut game = Game::season(19, config.clone()).unwrap();
    let rows = [74, 109, 87, 103].map(Some);
    assert_eq!(game.shared_loot_rows().unwrap(), rows);
    assert!(config.loot_rows.is_empty());

    let outcome = game.play(Policy::Baseline);
    for player in &game.players {
        let drops = &player.career.as_ref().unwrap().capture_loot;
        assert_eq!(drops[0].rewards.get(&Reward::Component), Some(&3));
        for (stage, drop) in drops.iter().enumerate() {
            assert_eq!(Some(drop.row), rows[stage]);
        }
    }
    let first = game.players.each_ref().map(|p| {
        let drop = &p.career.as_ref().unwrap().capture_loot[0];
        assert_eq!(drop.opened.len(), 1);
        drop.opened[0]
    });
    assert_eq!(first, [154, 151, 152, 152, 153, 152, 152, 153]);

    // Supplying the same rows must not shift any seat's private draws.
    let mut pinned = Game::season(
        19,
        Config {
            loot_rows: rows.into(),
            ..config
        },
    )
    .unwrap();
    assert_eq!(pinned.play(Policy::Baseline), outcome);
    for (a, b) in pinned.players.iter().zip(&game.players) {
        assert_eq!(
            a.career.as_ref().unwrap().capture_loot,
            b.career.as_ref().unwrap().capture_loot
        );
    }
}

#[test]
fn recorded_mode_shares_the_early_draw_and_skips_unobserved_late_stages() {
    let original = Game::season(33, Config::default()).unwrap();
    let base = original.shared_loot_rows().unwrap();
    assert!(base[0].is_some() && base[1].is_some());
    assert_eq!(base[2..], [None, None]);

    // Pin stage 1, leave stage 3 unavailable and resume at stage 4.
    let mut game = Game::season(
        33,
        Config {
            loot_rows: vec![Some(77), None, None, Some(96)],
            ..Config::default()
        },
    )
    .unwrap();
    assert!(game.season_draw().is_none());
    assert_eq!(
        game.shared_loot_rows().unwrap(),
        [Some(77), base[1], None, Some(96)]
    );
    game.play(Policy::Baseline);
    let expected = [77, base[1].unwrap(), 96];
    let mut complete = 0;
    for p in &game.players {
        let drops = &p.career.as_ref().unwrap().capture_loot;
        let rows: Vec<_> = drops.iter().map(|drop| drop.row).collect();
        assert!(rows.len() >= 2 && expected.starts_with(&rows));
        complete += usize::from(rows.len() == 3);
    }
    assert!(complete >= 2);
}

#[test]
fn high_stage_constraints_apply_before_filling_missing_rows() {
    let cfg = Config {
        loot_rows: vec![Some(77), None, Some(86), Some(96)],
        ..Config::tables()
    };
    let game = Game::season(-42, cfg.clone()).unwrap();
    let rows = game.shared_loot_rows().unwrap();
    let mask = game.season_draw().unwrap().high_stages;
    assert_eq!(mask & 0b1101, 0b1101);
    assert_eq!((rows[0], rows[2], rows[3]), (Some(77), Some(86), Some(96)));
    let is_high = crate::season::sampling::HIGH[1]
        .iter()
        .any(|e| Some(e.0) == rows[1]);
    assert_eq!(is_high, mask & 2 != 0);
    let legacy = Game::season(
        -42,
        Config {
            profile: Profile::PerSeatV1,
            ..cfg
        },
    )
    .unwrap();
    assert_eq!(game.season_draw(), legacy.season_draw());
    assert!(legacy.shared_loot_rows().is_none());
}
