//! Boundary probes for the locked unlock table. These exercise season
//! decisions and counters, not the accuracy of the combat producing them.
use super::*;
use crate::combat::ResultData;

#[test]
fn equipment_unlocks_need_the_right_holder_stars_level_and_item_count() {
    for (target, key, level, stars, items) in [
        (5, 13, 3, 2, 1),
        (47, 15, 3, 2, 1),
        (16, 10, 3, 1, 2),
        (16, 29, 3, 1, 2),
        (30, 2, 3, 1, 2),
        (30, 27, 3, 1, 2),
        (30, 1, 3, 1, 2),
        (56, 0, 7, 1, 3),
        (56, 23, 7, 1, 3),
    ] {
        for z in 1..=stars {
            for n in 0..=items {
                for l in level - 1..=level {
                    let mut g = special_board(&[key, 33]);
                    let p = &mut g.players[0];
                    p.level = l;
                    p.board[0].1 = z;
                    let c = p.career.as_mut().unwrap();
                    c.board[0].items = vec![14, 15, 16][..n].to_vec();
                    c.board[1].items = vec![14, 15, 16][n..].to_vec();
                    p.deployment();
                    assert_eq!(
                        p.unlocked[target],
                        z == stars && n == items && (level == 3 || l >= level),
                        "{target} {key} {l} {z} {n}"
                    );
                }
            }
        }
    }
    for key in [51, 67] {
        let mut g = special_board(&[key]);
        let p = &mut g.players[0];
        p.receive(key);
        assert!(!p.unlocked[73]);
        p.receive(key);
        assert!(p.unlocked[73]);
    }
}
#[test]
fn different_identities_and_individual_star_totals_have_distinct_thresholds() {
    for (target, level, keys) in [
        (39, 3, &[6, 7, 27][..]),
        (51, 7, &[3, 9, 18, 25]),
        (57, 7, &[1, 8, 12, 13]),
        (70, 7, &[10, 14, 29, 8, 15]),
    ] {
        for l in [level - 1, level] {
            for last in [keys[0], *keys.last().unwrap()] {
                let mut g = special_board(keys);
                let p = &mut g.players[0];
                p.board.last_mut().unwrap().0 = last;
                p.board[0].1 = 3;
                p.level = l;
                p.deployment();
                assert_eq!(
                    p.unlocked[target],
                    last != keys[0] && (level == 3 || level == l),
                    "{target} {l} {last}"
                );
            }
        }
    }
    for (target, level, keys, stars) in [
        (63, 7, &[8, 1][..], 5),
        (66, 7, &[4, 2], 6),
        (71, 3, &[6, 7, 19, 42], 12),
        (79, 3, &[1, 8, 22], 9),
    ] {
        for l in [level - 1, level] {
            for delta in [0, 1] {
                let mut team = keys.to_vec();
                team.push(keys[0]);
                let mut g = special_board(&team);
                let p = &mut g.players[0];
                p.level = l;
                for u in &mut p.board {
                    u.1 = 3;
                }
                p.board[keys.len() - 1].1 = stars - 3 * (keys.len() - 1) - delta;
                p.deployment();
                assert_eq!(
                    p.unlocked[target],
                    delta == 0 && (level == 3 || level == l),
                    "{target} {l} {delta}"
                );
            }
        }
    }
    for level in [7, 8] {
        for cells in [[13, 14], [14, 15], [0, 13]] {
            let mut g = special_board(&[0, 1]);
            let p = &mut g.players[0];
            p.level = level;
            p.board[0].2 = cells[0];
            p.board[1].2 = cells[1];
            p.deployment();
            assert_eq!(p.unlocked[88], level == 8 && cells == [13, 14]);
        }
    }
}

#[test]
fn rolls_before_the_stage_two_draft_include_free_rerolls() {
    for index in [6, 8] {
        let mut g = special_board(&[0]);
        g.index = index;
        g.queue.clear();
        for p in &mut g.players {
            p.remaining = 0;
        }
        let p = &mut g.players[0];
        p.remaining = 15;
        p.career.as_mut().unwrap().account.free_rolls = 2;
        p.gold = 4;
        for n in 1..=4 {
            g.step(&[1], Capture::None).unwrap();
            assert_eq!(g.players[0].unlocked[31], n == 4 && index == 6);
        }
        assert_eq!(g.players[0].gold, 0);
    }
}

fn fixture(own: usize, foes: usize) -> ResultData {
    ResultData {
        signed: 1,
        contributions: vec![(0, 0); own + foes],
        summary: vec![(1, 0); own + foes],
        ticks: 8,
        frames: vec![],
        counters: Default::default(),
        progress: vec![],
        summons: vec![],
        draw_loss: 0,
    }
}

#[test]
fn hyperpop_progress_requires_two_unique_members_and_their_own_casts() {
    for second in [13, 5] {
        let mut g = special_board(&[13, second, 0]);
        let p = &mut g.players[0];
        let mut r = fixture(3, 5);
        r.contributions[0] = (5, 0);
        r.contributions[1] = (4, 0);
        r.contributions[2] = (10, 50);
        r.summary[3..7].fill((0, 0));
        p.progress.heat_x2 = 1787;
        p.pvp(&r, false, 3);
        assert!(!p.unlocked[24] && !p.unlocked[32] && !p.unlocked[85]);
        assert_eq!(p.progress.heat_x2, if second == 13 { 1787 } else { 1799 });
        r.contributions[0] = (1, 0);
        r.contributions[1] = (0, 0);
        r.summary[3..].fill((1, 0));
        r.summary[7] = (0, 0);
        p.pvp(&r, false, 3);
        for target in [24, 32, 85] {
            assert_eq!(p.unlocked[target], second == 5, "{target}");
        }
    }
    let mut g = special_board(&[5, 13]);
    let p = &mut g.players[0];
    p.progress.heat_x2 = 1788;
    p.pvp(&fixture(2, 1), false, 2);
    assert_eq!(p.progress.heat_x2, 1800);
    assert!(p.unlocked[85]);
}
#[test]
fn one_champions_presence_enables_three_independent_counters() {
    for holder in [65, 0] {
        let mut g = special_board(&[holder, 1]);
        let p = &mut g.players[0];
        p.interest = 23;
        p.gold = 10;
        p.income((3, 3));
        let mut r = fixture(2, 1);
        r.signed = 39;
        r.summary[0].1 = 19_999;
        r.summary[1].1 = 5000;
        r.summary[2].1 = 99_999;
        p.pvp(&r, false, 2);
        assert!(!p.unlocked[64] && !p.unlocked[76] && !p.unlocked[77]);
        p.gold = 10;
        p.income((3, 5));
        r.signed = 1;
        r.summary[0].1 = 0;
        r.summary[1].1 = 1;
        p.pvp(&r, false, 2);
        for target in [64, 76, 77] {
            assert_eq!(p.unlocked[target], holder == 65, "{target}");
        }
    }
    for level in [6, 7] {
        for gold in [84, 85] {
            let mut g = special_board(&[1]);
            let p = &mut g.players[0];
            p.gold = gold;
            p.level = level;
            p.pvp(&fixture(1, 1), false, 1);
            p.combat_end_gold();
            assert_eq!(p.unlocked[82], level == 7 && gold == 85);
        }
    }
}

#[test]
fn neutral_combat_pays_gold_before_the_unlock_check() {
    let mut g = special_board(&[1]);
    g.index = 16; // stage 3-6, followed by a neutral round
    g.next_round();
    assert_eq!(g.kind(), "pve");
    let p = &mut g.players[0];
    p.level = 7;
    p.gold = 85;
    p.board[0].1 = 3;
    assert!(!p.unlocked[82]);
    g.advance(Capture::None, &mut vec![]);
    assert!(g.players[0].unlocked[82]);
}
#[test]
fn quests_require_both_halves_and_the_first_variant_wins() {
    for band in [4, 5] {
        let mut g = special_board(&[6, 7, 19, 42]);
        let p = &mut g.players[0];
        let c = p.career.as_mut().unwrap();
        c.quests.band = (1..=band).collect();
        c.quests.totals.composer_damage = 60_000;
        c.quests.earned = 319;
        p.quest_unlocks();
        assert_eq!(p.unlocked[90], band == 5);
        assert!(!p.unlocked[72]);
        p.career.as_mut().unwrap().quests.earned = 320;
        p.quest_unlocks();
        assert!(p.unlocked[72]);
        for u in &mut p.board {
            u.1 = 3;
        }
        p.deployment();
        assert!(!p.unlocked[71]);
    }
}
#[test]
fn the_fifth_tier_cannot_be_replaced_by_an_extra_seven_cost() {
    let mut pieces = [10, 29, 46, 54, 74, 90]
        .into_iter()
        .enumerate()
        .map(|(i, k)| Piece(k, 1, i as i32, vec![]))
        .collect::<Vec<_>>();
    let yes = |mask| crate::season::quests::all_tiers(&pieces, InstrumentCoverage::from_mask(mask));
    assert!(yes(31) && yes(63));
    for i in 0..5 {
        assert!(!yes(63 ^ (1 << i)));
    }
    pieces[4].0 = 90;
    assert!(!crate::season::quests::all_tiers(
        &pieces,
        InstrumentCoverage::from_mask(63)
    ));
}
#[test]
fn board_instruments_share_exact_cells_with_unlocks_and_avoid_dummies() {
    use super::instruments::{CLEAR, PIN};
    let mut g = special_board(&[10, 29, 46, 54, 74]);
    let p = &mut g.players[0];
    for (unit, cell) in p.board.iter_mut().zip([9, 11, 3, 4, 17]) {
        unit.2 = cell;
    }
    assert!(!p.legal().contains(&(PIN + 3)));
    assert!(p.legal().contains(&(PIN + 10)));
    assert!(!p.legal().contains(&(PIN + 28 + 10)));
    p.act(PIN + 27, &mut g.stock);
    p.deployment();
    assert!(!p.unlocked[84]);
    assert!(!p.season_lineup().cover.includes(17));
    p.act(PIN + 10, &mut g.stock);
    p.deployment();
    assert!(p.unlocked[84]);
    let opening = p.season_lineup();
    assert!(p.board.iter().all(|u| opening.cover.includes(u.2)));
    assert!(p.legal().contains(&CLEAR));
    p.career.as_mut().unwrap().board[4].items.push(56);
    assert!(p.legal().contains(&(PIN + 28)));
    assert!(!p.legal().contains(&(PIN + 28 + 10)));
    p.act(PIN + 28, &mut g.stock);
    p.board[3].2 = 10; // occupied preference falls back to a free cell
    let phase = &g.observation(0)["phase"]["instrument_tiles"];
    assert_ne!(phase[0], 10);
    assert_eq!(phase[1], 0);
    let p = &mut g.players[0];
    p.act(CLEAR, &mut g.stock);
    assert_eq!(p.career.as_ref().unwrap().instrument_cells, [None; 2]);
    p.board[2].2 = 23;
    p.act(PIN + 3, &mut g.stock);
    receive_augment(p, 109, 2);
    let side = p.season_lineup();
    assert_eq!(side.history.dummies.len(), 1);
    assert_ne!(side.history.dummies[0].cell, 3);
}
#[test]
fn pins_are_distinct_valid_cells_and_they_wait_until_activation() {
    for cells in [
        vec![0],
        vec![1, 27],
        vec![-1],
        vec![28],
        vec![3, 3],
        vec![0, 1, 2],
    ] {
        let cfg = Config {
            seats: vec![Plan {
                instruments: cells.clone(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let ok = cells == [0] || cells == [1, 27];
        assert_eq!(cfg.check().is_ok(), ok);
        if ok {
            let g = Game::season(23, cfg).unwrap();
            assert_eq!(
                g.observation(0)["phase"]["instrument_tiles"],
                serde_json::json!([null, null])
            );
        }
    }
}
