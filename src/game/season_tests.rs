mod loot;
mod unlocks;
use super::*;
use crate::combat::InstrumentCoverage;
use crate::season::{
    catalog::Tier,
    items::Holder,
    lobby::{Offers, Plan},
    quests::{Counters, Quests},
};

#[test]
fn high_gold_round_can_finish_its_rolls_without_extending_the_limit_forever() {
    let config: Config = serde_json::from_value(serde_json::json!({
        "sampling": "tables", "collab": 12, "encounter": 13, "slots": [13,11,13,13,9]
    }))
    .unwrap();
    let mut game = Game::season(17612, config).unwrap();
    assert_eq!(game.play(Policy::Baseline).capped, 0);
    let rich = &mut game.players[2];
    rich.gold = 259;
    rich.career.as_mut().unwrap().account.free_rolls = 0;
    assert_eq!(season::planning_limit(rich), 193);
    rich.career.as_mut().unwrap().account.free_rolls = 10;
    assert_eq!(season::planning_limit(rich), 203);
}

#[test]
fn sampled_season_repeats_when_captured_and_never_leaks_later_upgrade_draws() {
    let config: Config =
        serde_json::from_str(include_str!("../../examples/season-19.1c.json")).unwrap();
    let mut a = Game::season(19, config.clone()).unwrap();
    let mut b = Game::season(19, config).unwrap();
    assert_eq!(a.season_draw(), b.season_draw());
    assert_eq!(a.season_draw().unwrap().encounter, 8);
    let mut max_loot = 0;
    while !a.done() {
        let ids: Vec<_> = a
            .ready()
            .into_iter()
            .map(|i| a.choose(i, Policy::Baseline))
            .collect();
        let same: Vec<_> = b
            .ready()
            .into_iter()
            .map(|i| b.choose(i, Policy::Baseline))
            .collect();
        assert_eq!(ids, same);
        a.step(&ids, Capture::None).unwrap();
        let row = b.step(&ids, Capture::Compact).unwrap().unwrap();
        for s in row["samples"].as_array().unwrap() {
            let o = &s["observation"];
            assert!(o.get("sampled").is_none() && o["season"].get("high_stages").is_none());
            for key in ["loot_rows", "shared_loot_rows"] {
                assert!(o.get(key).is_none() && o["season"].get(key).is_none());
            }
        }
        for p in &a.players {
            let c = p.career.as_ref().unwrap();
            assert!(!c.pending_rewards.iter().any(|r| r == "beat_drop"));
            max_loot = max_loot.max(c.capture_loot.len());
            for (n, drop) in c.capture_loot.iter().enumerate() {
                assert_eq!(a.shared_loot_rows().unwrap()[n], Some(drop.row));
                let high = a.season_draw().unwrap().high_stages & (1 << n) != 0;
                assert_eq!(
                    crate::season::sampling::HIGH[n]
                        .iter()
                        .any(|e| e.0 == drop.row),
                    high
                );
            }
        }
        check_state(&a);
    }
    assert_eq!(max_loot, 4);
    assert_eq!(a.outcome(), b.outcome());
}

#[test]
fn unique_rewards_resume_after_a_full_bench_without_awarding_repeat_keys() {
    let mut game = Game::season(15248, Config::default()).unwrap();
    let p = &mut game.players[0];
    for (k, supply) in game.stock.iter_mut().enumerate().take(8) {
        p.bench.push(Piece(k, 1, -1, vec![]));
        *supply -= 1;
        p.career.as_mut().unwrap().bench.push(Holder::default());
    }
    p.career
        .as_mut()
        .unwrap()
        .draws
        .push(rewards::Draw::distinct(4, 4));
    p.distribute(&mut game.stock);
    assert_eq!(p.bench.len(), 9);
    assert_eq!(p.career.as_ref().unwrap().draws.len(), 1);
    // Simulate selling the original eight, leaving the first reward.
    for u in p.bench.drain(0..8) {
        game.stock[u.0] += 1;
    }
    p.career.as_mut().unwrap().bench.drain(0..8);
    p.distribute(&mut game.stock);
    let keys = p
        .bench
        .iter()
        .map(|q| q.0)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(keys.len(), 4);
    assert!(keys.iter().all(|&k| RULES.units[k].cost == 4));
    assert!(p.career.as_ref().unwrap().draws.is_empty());
    check_state(&game);
}

fn setup() -> Config {
    Config {
        collab: Some(5),
        tiers: Some([Tier::Silver, Tier::Gold, Tier::Prismatic]),
        slots: vec![13, 11, 9, 13],
        loot_rows: vec![Some(77), Some(114), Some(86), Some(93)],
        ..Default::default()
    }
}

fn check_state(g: &Game) {
    let mut totals = g.stock;
    assert!(totals.iter().all(|v| *v >= 0));
    for (i, p) in g.players.iter().enumerate() {
        assert!(p.gold >= 0 && p.bench.len() <= 9);
        if g.placements[i] == 0 {
            let c = p.career.as_ref().unwrap();
            assert_eq!(p.board.len(), c.board.len());
            assert_eq!(p.bench.len(), c.bench.len());
            assert!(p.bag.is_empty());
            assert!(c.board.iter().chain(&c.bench).all(|v| v.items.len() <= 3));
            assert!(c.account.free_rolls >= 0);
            assert_eq!(
                p.board
                    .iter()
                    .fold(0u32, |n, p| n | (1 << p.2))
                    .count_ones() as usize,
                p.board.len()
            );
        }
        if let Some(c) = &p.career {
            for &k in &c.four_shop {
                totals[k] += 3;
            }
            if let Some((k, _)) = c.attraction {
                totals[k] += 1;
            }
            for (piece, _) in &c.overflow {
                totals[piece.0] += player::copies(piece);
            }
        }
        for piece in p.board.iter().chain(&p.bench) {
            totals[piece.0] += player::copies(piece);
        }
        for &k in p.shop.iter().flatten() {
            totals[k] += 1;
        }
    }
    for (k, n) in totals.iter().enumerate() {
        assert_eq!(*n, RULES.units[k].supply, "card {k}");
    }
}

#[test]
fn purchase_refresh_and_quests_use_independent_counters() {
    let mut q = Quests::default();
    let mut rng = Random::seed(&[77]);
    let team = [Piece(43, 1, 0, vec![])];
    let mut gold = 9;
    q.refresh(&team, 2, &mut rng);
    assert_eq!(q.offer, Some(1));
    assert!(q.buy(&[], &mut gold).is_err());
    q.buy(&team, &mut gold).unwrap();
    q.refresh(&team, 2, &mut rng);
    assert_eq!((q.offer, gold), (None, 8));
    q.band = vec![1, 2, 3, 4, 5];
    q.totals = Counters {
        captivated_ticks: 1099,
        cheers: 249,
        inspirations: 19,
        composer_damage: 59999,
        ..Default::default()
    };
    assert!(q.unlocks(10).next().is_none());
    q.after_pvp(
        &team,
        Counters {
            captivated_ticks: 1,
            cheers: 1,
            inspirations: 1,
            composer_damage: 1,
            ..Default::default()
        },
        1,
        true,
    );
    assert_eq!(q.unlocks(9).collect::<Vec<_>>(), [62, 75, 90]);
    assert_eq!(q.unlocks(10).collect::<Vec<_>>(), [62, 75, 90, 93]);
    let mut q = Quests::default();
    let party = [4, 27, 38, 44, 66].map(|k| Piece(k, 1, 0, vec![]));
    for _ in 0..10 {
        q.after_pvp(&party[..3], Counters::default(), 3, true);
    }
    assert_eq!((q.earned, q.bling), (320, 320));
    q.b_side = true;
    let out = q.after_pvp(&party, Default::default(), 0, true);
    assert_eq!((out.xp, out.health, q.bling, q.earned), (2, 2, 256, 320));
    q.after_pvp(&party, Default::default(), 0, false);
    assert_eq!((q.bling, q.earned), (280, 344));
    assert_eq!(q.unlocks(9).next(), Some(72));
}

#[test]
fn moving_and_merging_keep_history_on_the_recipient() {
    let mut g = Game::season(11, setup()).unwrap();
    let p = &mut g.players[0];
    let c = p.career.as_mut().unwrap();
    p.board = vec![Piece(7, 1, 0, vec![])];
    c.board = vec![Holder {
        ribbons: 3,
        items: vec![2],
        ..Default::default()
    }];
    p.bench = vec![Piece(7, 1, -1, vec![])];
    c.bench = vec![Holder {
        ribbons: 5,
        items: vec![6],
        ..Default::default()
    }];
    p.act(47, &mut g.stock);
    assert_eq!(p.career.as_ref().unwrap().board[0].ribbons, 5);
    p.receive(7);
    assert_eq!((p.board[0].1, p.board[0].2), (2, 0));
    let v = &p.career.as_ref().unwrap().board[0];
    assert_eq!(v.ribbons, 8);
    assert_eq!(v.items, [crate::season::items::recipe(2, 6).unwrap()]);
    p.act(37, &mut g.stock);
    assert!(p.board.is_empty());
    assert_eq!(p.career.as_ref().unwrap().bench[0].ribbons, 8);
    p.act(28, &mut g.stock);
    let side = p.season_lineup();
    assert_eq!(side.history.units[0].ribbon_kills, 8);
}

#[test]
fn instrument_tiers_and_shop_slots() {
    let pieces = [0, 15, 33, 49, 71]
        .into_iter()
        .enumerate()
        .map(|(n, k)| Piece(k, 1, n as i32, vec![]))
        .collect::<Vec<_>>();
    assert!(!crate::season::quests::all_tiers(
        &pieces,
        InstrumentCoverage::from_mask(15)
    ));
    assert!(crate::season::quests::all_tiers(
        &pieces,
        InstrumentCoverage::from_mask(31)
    ));
    let mut offers = Offers::new(2, None, Some(Tier::Gold), &[], &mut Random::seed(&[5]));
    let start = offers.visible.clone();
    offers.replace(1).unwrap();
    assert_ne!(start[1], offers.visible[1]);
    assert_eq!(start[2], offers.visible[2]);
    assert!(offers.replace(1).is_err());
    assert!(Config {
        seats: vec![Plan {
            picks: [Some(335), Some(334), None],
            ..Default::default()
        }],
        ..Default::default()
    }
    .check()
    .is_err());
}
#[test]
fn optional_game_has_one_shared_draft_and_identical_results_when_traced() {
    for (seed, policy, cap) in [
        (13, Policy::Random, Capture::Compact),
        (19, Policy::Baseline, Capture::Frames),
    ] {
        let mut g = Game::season(seed, setup()).unwrap();
        let mut trace = Game::season(seed, setup()).unwrap();
        let mut draft = false;
        assert_eq!(g.kind(), "encounter");
        while !g.done() {
            check_state(&g);
            assert_eq!(g.ready(), trace.ready());
            let mut ids = Vec::new();
            for i in g.ready() {
                assert_eq!(g.legal(i), trace.legal(i));
                let action = g.choose(i, policy);
                assert_eq!(action, trace.choose(i, policy));
                ids.push(action);
            }
            if g.round() == (2, 4) && !draft {
                assert_eq!(g.offers.len(), 13);
                assert_eq!(g.queue.len(), 8);
                assert!(g.legal(g.ready()[0]).contains(&512));
                draft = true;
            }
            g.step(&ids, Capture::None).unwrap();
            trace.step(&ids, cap).unwrap();
        }
        assert!(draft);
        check_state(&g);
        assert_eq!(g.outcome(), trace.outcome());
        assert!(g.outcome().unwrap().rounds <= 53);
    }
}
#[test]
fn bounded_choices_for_every_configured_encounter() {
    for seed in 1..=25 {
        let mut g = Game::season(
            seed,
            Config {
                encounter: Some(seed as u16),
                ..setup()
            },
        )
        .unwrap();
        let policy = if seed % 3 == 0 {
            Policy::Random
        } else {
            Policy::Baseline
        };
        while !g.done() {
            let ids = g
                .ready()
                .into_iter()
                .map(|i| g.choose(i, policy))
                .collect::<Vec<_>>();
            g.step(&ids, Capture::None).unwrap();
            check_state(&g);
        }
    }
}

fn pick_now(g: &mut Game, id: u16) {
    let p = &mut g.players[0];
    let choice = crate::season::catalog::card(id).unwrap();
    let c = p.career.as_mut().unwrap();
    c.stage = choice.stages[0];
    c.offers = Offers::new(c.stage, Some(id), None, &[], &mut c.cards);
    p.upgrades = vec![choice.key.clone()];
    p.act(player::UPGRADE, &mut g.stock);
    p.distribute(&mut g.stock);
}

#[test]
fn same_choice_can_grant_units_now_and_keep_its_combat_effect() {
    let mut g = Game::season(91, setup()).unwrap();
    pick_now(&mut g, 91);
    let p = &mut g.players[0];
    assert_eq!(p.bench.iter().map(|v| v.0).collect::<Vec<_>>(), [4, 27, 44]);
    assert!(p
        .season_lineup()
        .tags
        .contains(&crate::combat::Augment::PainIntoPassion));
    check_state(&g);
    let mut g = Game::season(160, setup()).unwrap();
    pick_now(&mut g, 160);
    let c = g.players[0].career.as_mut().unwrap();
    c.series_round(2, 2);
    c.series_round(3, 1);
    c.series_round(3, 2);
    c.series_round(4, 1);
    assert_eq!(c.bag.iter().filter(|&&v| (50..=71).contains(&v)).count(), 3);
    for id in [40, 189, 223] {
        let mut g = Game::season(758, setup()).unwrap();
        pick_now(&mut g, id);
        assert!(g.players[0]
            .bench
            .iter()
            .any(|v| v.1 == 2 && (id != 223 || v.0 == 13)));
        check_state(&g);
    }
}

#[test]
fn takedown_milestone_only_counts_the_occupied_champion_hex() {
    let mut g = special_board(&[12, 13]);
    let p = &mut g.players[0];
    p.gift_pick(217);
    let before = p.gold;
    let r = crate::combat::ResultData {
        signed: 1,
        contributions: vec![(0, 4), (0, 6), (0, 9)],
        summary: vec![(1, 0); 3],
        ticks: 10,
        frames: vec![],
        counters: Default::default(),
        progress: vec![],
        summons: vec![],
        draw_loss: 0,
    };
    p.challenge_rewards(&r, 0, false, true, false);
    assert_eq!(p.gold, before);
    p.board[0].2 = 27;
    p.challenge_rewards(&r, 0, false, true, false);
    assert_eq!(p.gold, before);
    p.challenge_rewards(&r, 1, true, true, false);
    assert_eq!(p.gold, before + 2);
    assert_eq!(p.career.as_ref().unwrap().tracks[0].count, 0);
}

#[test]
fn direct_grants_do_not_stop_at_the_gold_payment() {
    let mut g = Game::season(139, setup()).unwrap();
    let gold = g.players[0].gold;
    pick_now(&mut g, 139);
    let p = &g.players[0];
    assert_eq!(p.gold, gold + 9);
    assert!(p
        .bench
        .iter()
        .any(|q| q.1 == 3 && RULES.units[q.0].cost == 1));
    check_state(&g);
    let mut g = Game::season(162, setup()).unwrap();
    let gold = g.players[0].gold;
    pick_now(&mut g, 162);
    let p = &g.players[0];
    assert_eq!(p.gold, gold + 2);
    assert_eq!(
        p.career
            .as_ref()
            .unwrap()
            .bag
            .iter()
            .filter(|&&k| (50..=71).contains(&k))
            .count(),
        2
    );
    check_state(&g);
}

#[test]
fn expedition_requires_the_physical_last_slot_and_stops_after_the_reward() {
    let mut g = Game::season(304, setup()).unwrap();
    pick_now(&mut g, 304);
    let p = &mut g.players[0];
    assert_eq!(p.bench.len(), 1);
    p.bench_round(&mut g.stock);
    assert_eq!(p.bench.len(), 1);
    assert_eq!(p.career.as_ref().unwrap().tracks[0].count, 0);
    p.career.as_mut().unwrap().bench[0].items.push(8);
    let gold = p.gold;
    let send = |p: &mut Player, stock: &mut [i32; 94]| {
        assert!(p.legal().contains(&(bench::MOVE_SLOT + 8)));
        p.act(bench::MOVE_SLOT + 8, stock);
        p.distribute(stock);
        assert_eq!(p.bench[0].2, -9);
        p.bench_round(stock);
    };
    send(p, &mut g.stock);
    assert_eq!(p.gold, gold);
    assert!(p.bench.is_empty());
    assert!(p.career.as_ref().unwrap().bag.contains(&8));
    for k in [49, 51, 52] {
        g.stock[k] -= 3;
        p.receive_ranked(k, 2);
        send(p, &mut g.stock);
    }
    assert_eq!(p.gold, gold + 15);
    let c = p.career.as_ref().unwrap();
    assert_eq!(c.tracks[0].count, 33);
    assert!(c.bag.contains(&148));
    assert_eq!(c.draws, [rewards::Draw::Tier(5); 2]);
    assert_eq!(c.armory.kind, Some(crate::season::armory::Kind::Component));
    p.distribute(&mut g.stock);
    p.bench_round(&mut g.stock);
    assert_eq!(p.bench.len(), 2);
    assert_eq!(p.gold, gold + 15);
    check_state(&g);
}

#[test]
fn rightmost_three_preserve_cost_stars_and_bench_holes_when_rerolling() {
    let mut g = Game::season(177, setup()).unwrap();
    pick_now(&mut g, 177);
    let p = &mut g.players[0];
    for (k, rank) in [(49, 2), (27, 1), (12, 1), (33, 1)] {
        g.stock[k] -= if rank == 2 { 3 } else { 1 };
        p.receive_ranked(k, rank);
    }
    p.distribute(&mut g.stock);
    p.career.as_mut().unwrap().bench[0].items.push(8);
    p.act(bench::MOVE_SLOT + 8, &mut g.stock);
    p.act(bench::MOVE_SLOT + 9 + 6, &mut g.stock);
    p.distribute(&mut g.stock);
    // A swap targets a slot, not an index in the bench vector.
    p.act(bench::MOVE_SLOT + 9 + 8, &mut g.stock);
    assert_eq!(
        p.bench.iter().map(|v| v.2).collect::<Vec<_>>(),
        [-7, -9, -3, -4]
    );
    p.bench_round(&mut g.stock);
    assert!(p.bench[0].0 != 49 && p.bench[1].0 != 27);
    assert_eq!(p.bench[0].1, 2);
    assert_eq!(RULES.units[p.bench[0].0].cost, 4);
    assert_eq!(RULES.units[p.bench[1].0].cost, 2);
    assert_eq!((p.bench[2].0, p.bench[3].0), (12, 33));
    assert_eq!(p.career.as_ref().unwrap().bench[0].items, [8]);
    check_state(&g);
}

#[test]
fn four_cost_shop_charges_one_purchase_and_releases_all_other_reservations() {
    for id in special_shop::BUY..=special_shop::SKIP {
        let mut g = Game::season(230, setup()).unwrap();
        let old = g.players[0].gold;
        let bank = g.stock;
        let row = g.players[0].shop;
        pick_now(&mut g, 230);
        check_state(&g);
        let p = &mut g.players[0];
        let keys = p.career.as_ref().unwrap().four_shop.clone();
        assert_eq!(keys.len(), 5);
        assert_eq!(p.gold, old + 16);
        for &k in &keys {
            assert_eq!(RULES.units[k].cost, 4);
            assert_eq!(g.stock[k], bank[k] - 3);
        }
        assert!(p.legal().contains(&id));
        p.act(id, &mut g.stock);
        assert!(p.career.as_ref().unwrap().four_shop.is_empty());
        assert_eq!(p.shop, row);
        assert!(!p.legal().iter().any(|i| (540..=545).contains(i)));
        if id == special_shop::SKIP {
            assert_eq!(g.stock, bank);
            assert_eq!(p.gold, old + 16);
        } else {
            let k = keys[id - special_shop::BUY];
            assert_eq!(p.gold, old + 4);
            assert!(p.bench.iter().any(|v| v.0 == k && v.1 == 2));
            assert_eq!(g.stock[k], bank[k] - 3);
        }
        check_state(&g);
    }
}

#[test]
fn ladder_advances_one_rung_each_pvp_and_warpath_only_pays_once() {
    use crate::season::armory::Kind;
    let mut g = Game::season(105, setup()).unwrap();
    pick_now(&mut g, 105);
    let c = g.players[0].career.as_mut().unwrap();
    c.qualifying_traits = 12;
    assert_eq!(c.round_prizes(0, false, 0), 0);
    assert_eq!(c.round_prizes(0, true, 0), 1);
    assert!(c.bag.contains(&140));
    for _ in 0..7 {
        c.round_prizes(0, true, 0);
    }
    assert_eq!(c.tracks[0].count, 8);
    assert!(c.bag.contains(&143));
    assert_eq!(c.round_prizes(0, true, 0), 0);
    c.qualifying_traits = 14;
    assert_eq!(c.round_prizes(0, true, 0), 15);
    assert!(c.bag.ends_with(&[130, 141, 147]));
    assert_eq!(c.round_prizes(0, true, 0), 10);
    assert!(c.bag.contains(&148));
    assert_eq!(c.round_prizes(0, true, 0), 0);

    let mut g = Game::season(318, setup()).unwrap();
    pick_now(&mut g, 318);
    let c = g.players[0].career.as_mut().unwrap();
    c.round_prizes(79, true, 2);
    assert!(c.draws.is_empty());
    c.round_prizes(3, true, 1);
    c.round_prizes(8, true, 3);
    assert_eq!(
        c.draws,
        [
            rewards::Draw::Pair(4),
            rewards::Draw::Tier(5),
            rewards::Draw::Tier(5),
            rewards::Draw::Tier(5)
        ]
    );
    assert_eq!(c.armory.kind, Some(Kind::Completed));
    c.pick_armory(0);
    assert_eq!(c.armory.kind, Some(Kind::Completed));
    c.pick_armory(0);
    assert_eq!(c.armory.kind, None);
    g.players[0].distribute(&mut g.stock);
    check_state(&g);
}

#[test]
fn dance_party_rolls_once_per_surviving_winner() {
    let mut g = Game::season(249, setup()).unwrap();
    pick_now(&mut g, 249);
    let c = g.players[0].career.as_mut().unwrap();
    c.choreographers = 3;
    let n = (0..20000).map(|_| c.round_prizes(1, true, 5)).sum::<i32>();
    assert!((n - 50000).abs() < 650);
    c.choreographers = 7;
    assert_eq!(c.round_prizes(0, true, 0), 0);
    assert_eq!(c.round_prizes(3, true, 3), 3);
}

#[test]
fn delayed_cape_and_two_star_grants_use_the_exact_item_and_rank() {
    use crate::season::schedule::{Gift, Track};
    let mut kitchen = Track::selected(82);
    let mut prizes = vec![];
    for n in 1..=6 {
        kitchen.battle(Counters::default(), Some(true), 100, &mut prizes);
        if n < 3 {
            assert!(prizes.is_empty());
        } else {
            assert_eq!(prizes, [(82, Gift::Item(12))]);
        }
    }
    for (id, k) in [(62, 27), (76, 28)] {
        let mut game = Game::season(id.into(), setup()).unwrap();
        let p = &mut game.players[0];
        let stock = game.stock[k];
        p.career.as_mut().unwrap().stage = 3;
        p.gift_pick(id);
        game.stock[k] = 2;
        p.distribute(&mut game.stock);
        assert_eq!(game.stock[k], 2);
        assert_eq!(
            p.career.as_ref().unwrap().draws,
            [rewards::Draw::Ranked(k, 2)]
        );
        game.stock[k] = stock;
        p.distribute(&mut game.stock);
        assert!(p.bench.iter().any(|v| v.0 == k && v.1 == 2));
        assert_eq!(game.stock[k], stock - 3);
        check_state(&game);
    }
}

#[test]
fn each_recorded_pick_has_a_stable_result_and_uses_real_stock() {
    for id in 1..=350 {
        let card = crate::season::catalog::card(id).unwrap();
        let stage = card.stages[0];
        let mut g = Game::season(3300 + id as i64, setup()).unwrap();
        let p = &mut g.players[0];
        p.gold = 100;
        p.level = 4;
        let c = p.career.as_mut().unwrap();
        c.stage = stage;
        c.offers = Offers::new(stage, Some(id), None, &[], &mut c.cards);
        p.upgrades = vec![card.key.clone()];
        p.act(super::player::UPGRADE, &mut g.stock);
        p.distribute(&mut g.stock);
        let chosen = p.career.as_ref().unwrap().account.cards();
        assert_eq!(
            chosen.len(),
            1 + usize::from(card.grants_tier().is_some()),
            "{id}"
        );
        if let Some(tier) = card.grants_tier() {
            assert_eq!(crate::season::catalog::card(chosen[1]).unwrap().tier, tier);
        }
        assert_eq!(chosen[0], id);
        for round in 1..=14 {
            let p = &mut g.players[0];
            let x = Counters {
                attacks: 100,
                swift: 99,
                taken: 10001,
                mana: 900,
                physical: 9001,
                ..Default::default()
            };
            p.gift_battle(
                x,
                if round % 5 == 0 {
                    None
                } else {
                    Some(round % 2 == 1)
                },
                1,
            );
            p.distribute(&mut g.stock);
            while p.career.as_ref().unwrap().armory.kind.is_some() {
                p.act(seat::PICK_ITEM, &mut g.stock)
            }
            assert!(
                p.career
                    .as_ref()
                    .unwrap()
                    .bag
                    .iter()
                    .all(|&i| (1..=174).contains(&i)),
                "item for {id}"
            );
            check_state(&g);
        }
    }
}

#[test]
fn original_only_slots_and_two_slot_boss_are_preserved_across_swaps() {
    let mut g = Game::season(87, setup()).unwrap();
    let p = &mut g.players[0];
    p.level = 2;
    p.receive(90);
    p.receive(1);
    assert!(!p.legal().contains(&28));
    assert!(p.legal().contains(&29));
    assert!(p.legal().contains(&47));
    p.act(47, &mut g.stock);
    assert_eq!(p.squad_used(), 2);
    assert!(!p.legal().contains(&29));
    p.level = 3;
    assert!(p.legal().contains(&29));
}
#[test]
fn hand_uses_the_end_of_planning_shop_and_never_consumes_phantom_copies() {
    use crate::season::hands::Hand;
    let mut g = Game::season(8600, setup()).unwrap();
    let seat = 0;
    let p = &mut g.players[seat];
    p.board.push(Piece(86, 1, 0, vec![]));
    p.career.as_mut().unwrap().board.push(Holder::default());
    g.stock[86] -= 1;
    // Free refresh counts, including if slots are bought afterwards.
    g.index = 3;
    g.next_round();
    assert!(g.players[seat].career.as_ref().unwrap().rolled);
    g.players[seat].locked = true;
    g.next_round();
    assert!(!g.players[seat].career.as_ref().unwrap().rolled);
    g.refresh(&mut [seat]);
    assert!(g.players[seat].career.as_ref().unwrap().rolled);
    g.release(seat, false);
    let p = &mut g.players[seat];
    p.shop = [Some(54), Some(54), None, Some(54), Some(54)];
    g.stock[54] -= 4;
    p.shop_reward();
    p.shop_reward();
    p.distribute(&mut g.stock);
    assert!(p.bench.iter().any(|q| q.0 == 54 && q.1 == 2));
    let c = p.career.as_ref().unwrap();
    assert_eq!(c.last_hand.unwrap().hand, Hand::Partner);
    assert!(!c.five_paid);
    assert!(c.bag.ends_with(&[56, 88, 140]));
    check_state(&g);
    g.release(seat, false);
    let p = &mut g.players[seat];
    p.shop = [Some(60); 5];
    g.stock[60] -= 5;
    p.career.as_mut().unwrap().rolled = true;
    p.shop_reward();
    p.distribute(&mut g.stock);
    assert_eq!(
        p.career.as_ref().unwrap().draws,
        [rewards::Draw::Ranked(60, 3)]
    );
    check_state(&g);
    g.release(seat, false);
    let p = &mut g.players[seat];
    p.distribute(&mut g.stock);
    assert!(p.bench.iter().any(|q| q.0 == 60 && q.1 == 3));
    assert!(p.career.as_ref().unwrap().draws.is_empty());
    check_state(&g);
    let p = &mut g.players[seat];
    let keys = [16, 17, 18, 19, 20];
    for k in keys {
        g.stock[k] -= 1;
    }
    p.shop = keys.map(Some);
    for _ in 0..2 {
        p.career.as_mut().unwrap().rolled = true;
        p.shop_reward();
        let c = p.career.as_ref().unwrap();
        assert_eq!(c.last_hand.unwrap().hand, Hand::Five);
        assert!(c.five_paid);
    }
    p.distribute(&mut g.stock);
    check_state(&g);
}

#[test]
fn shop_hand_contract_and_emblems_have_independent_boundaries() {
    use crate::season::quests::earned_emblems;
    assert_eq!(earned_emblems(0, 14), 0);
    assert_eq!(earned_emblems(14, 15), 1);
    assert_eq!(earned_emblems(15, 104), 0);
    assert_eq!(earned_emblems(104, 211), 2);
    assert_eq!(earned_emblems(0, 4985), 13);
    assert_eq!(earned_emblems(4985, 4999), 0);
    let mut g = Game::season(20, setup()).unwrap();
    let p = &mut g.players[0];
    p.board = vec![Piece(86, 1, 0, vec![]), Piece(74, 1, 7, vec![])];
    p.career.as_mut().unwrap().board = vec![Holder::default(); 2];
    p.shop = [Some(1), Some(2), Some(33), Some(16), Some(17)];
    p.career.as_mut().unwrap().rolled = false;
    let before = p.gold;
    p.shop_reward();
    assert_eq!(p.gold, before);
    p.career.as_mut().unwrap().rolled = true;
    p.shop_reward();
    p.shop_reward();
    assert_eq!(p.gold, before + 1);
    for tick in 0..=8 {
        p.career.as_mut().unwrap().fights = tick;
        p.planning_rewards();
        p.planning_rewards();
        assert_eq!(
            p.career
                .as_ref()
                .unwrap()
                .bag
                .iter()
                .filter(|&&i| i == 149)
                .count(),
            tick / 4 + 1
        );
    }
    let c = p.career.as_mut().unwrap();
    c.rolled = true;
    p.shop[2] = Some(3);
    p.shop_reward();
    assert!(matches!(
        &p.career.as_ref().unwrap().draws[..],
        [super::rewards::Draw::Tier(3..=5)]
    ));
    let group = 1 << 9;
    let mut rng = Random::seed(&[9]);
    assert_eq!(
        crate::season::items::inactive_emblem(!group, &mut rng),
        Some(71)
    );
    assert_eq!(
        crate::season::items::inactive_emblem(u32::MAX, &mut rng),
        None
    );
}

#[test]
fn shrinking_a_full_bench_preserves_stock_and_expires_after_five_fights() {
    let mut g = Game::season(17, Config::default()).unwrap();
    let p = &mut g.players[0];
    p.level = 4;
    let c = p.career.as_mut().unwrap();
    c.stage = 2;
    c.bag.clear();
    for (k, available) in g.stock.iter_mut().enumerate().take(9) {
        p.bench.push(Piece(k, 1, -1, vec![]));
        c.bench.push(Holder::default());
        *available -= 1;
    }
    p.board.push(Piece(10, 2, 4, vec![]));
    c.board.push(Holder::default());
    g.stock[10] -= 3;
    p.gift_pick(49);
    assert_eq!(p.squad_limit(), 1);
    assert_eq!(p.board[0].0, 10);
    assert_eq!(p.career.as_ref().unwrap().overflow.len(), 1);
    check_state(&g);
    let p = &mut g.players[0];
    p.act(19, &mut g.stock);
    p.distribute(&mut g.stock);
    assert!(p.career.as_ref().unwrap().overflow.is_empty());
    let before = p.xp;
    for i in 0..6 {
        let delta = Counters {
            solo_kills: 1,
            ..Default::default()
        };
        p.gift_battle(delta, (i != 3).then_some(false), 0);
        assert_eq!(p.squad_limit(), if i < 4 { 1 } else { 4 });
        assert_eq!(
            p.career.as_ref().unwrap().bag.len(),
            if i < 4 { 0 } else { 2 }
        );
    }
    assert_eq!(p.xp, before + 5);
    check_state(&g);
}

#[test]
fn converted_roster_returns_inventory_and_all_copies_before_pair_draw() {
    let mut g = Game::season(72, Config::default()).unwrap();
    let p = &mut g.players[0];
    let c = p.career.as_mut().unwrap();
    c.stage = 3;
    c.bag.clear();
    c.account.pick(108, 3, 100, 0, &mut c.cards).unwrap();
    c.bench.push(Holder {
        items: vec![1],
        ..Default::default()
    });
    p.bench.push(Piece(7, 2, -1, vec![]));
    g.stock[7] -= 3;
    let expected = (RULES.units[p.board[0].0].hp[0] + RULES.units[7].hp[1]) * 60 / 100;
    p.convert_team(&mut g.stock);
    let c = p.career.as_mut().unwrap();
    assert_eq!(c.bag, [1]);
    assert!(p.board.is_empty());
    assert_eq!(c.converted_hp, expected);
    c.stage = 4;
    assert_eq!(
        c.dummy_lineup(&p.board, [None; 2])[0].health,
        expected + 1150
    );
    p.distribute(&mut g.stock);
    assert_eq!(p.bench.len(), 1);
    assert_eq!(p.bench[0].1, 2);
    let s = &RULES.units[p.bench[0].0];
    assert_eq!(s.cost, 2);
    assert_ne!(s.role, crate::rules::Role::Tank);
    check_state(&g);
}

#[test]
fn booster_draws_consume_all_copies_even_when_another_stack_exists() {
    for stage in 2..=4 {
        let rows = crate::season::packs::rows(stage);
        for (i, row) in rows.iter().enumerate() {
            let mut g = Game::season(940 + stage as i64, Config::default()).unwrap();
            let p = &mut g.players[0];
            let c = p.career.as_mut().unwrap();
            c.plan.packs[stage - 2] = Some(i + 1);
            c.stage = stage;
            c.pack_reward();
            c.pack_reward();
            assert_eq!(c.draws.len(), row.1.len());
            p.distribute(&mut g.stock);
            assert!(p.career.as_ref().unwrap().draws.is_empty());
            let total = p
                .bench
                .iter()
                .chain(&p.board)
                .map(player::copies)
                .sum::<i32>();
            assert_eq!(
                total,
                1 + row.1.iter().map(|(_, k)| [1, 3, 9][k - 1]).sum::<i32>()
            );
            check_state(&g);
        }
    }
}

#[test]
fn transformation_retains_cell_and_star_and_keeps_the_final_normal_offer() {
    let plan = Plan {
        picks: [Some(190), Some(178), Some(22)],
        bonus_gold: Some(99),
        ..Default::default()
    };
    let cfg = Config {
        seats: vec![plan],
        ..Default::default()
    };
    let mut g = Game::season(743, cfg).unwrap();
    let p = &mut g.players[0];
    let c = p.career.as_mut().unwrap();
    c.account.pick(190, 2, 0, 0, &mut c.cards).unwrap();
    c.bag = vec![25, 141];
    c.board[0].items.push(1);
    c.stage = 3;
    c.offers = Offers::new(3, Some(178), None, &[], &mut c.cards);
    let gold = p.gold;
    let old = p.board[0].0;
    p.board[0].1 = 2;
    g.stock[old] -= 2;
    let before = g.stock[old];
    p.upgrades.push("recorded".into());
    p.act(super::player::UPGRADE, &mut g.stock);
    let c = p.career.as_mut().unwrap();
    assert_eq!(p.gold, gold + 21);
    assert_eq!(g.stock[old], before + 3);
    assert_eq!(p.board[0].1, 2);
    assert_eq!(p.board[0].2, 3);
    assert_eq!(RULES.units[p.board[0].0].cost, 2);
    assert_eq!(c.bag.len(), 4);
    assert!(c.bag.contains(&141) && c.board[0].items.is_empty());
    assert_ne!(c.bag[0], 25);
    c.account.pick(22, 4, p.gold, 0, &mut c.cards).unwrap();
    assert_eq!(c.account.cards(), [190, 178, 99, 22]);
    assert!(c.account.pick_bonus(34, p.gold, 0, &mut c.cards).is_err());
    check_state(&g);
}

#[test]
fn observed_egg_hatches_after_eleven_ticks_and_missing_chaos_is_visible() {
    use crate::season::windfalls::Chaos;
    for id in [97, 116] {
        let mut g = Game::season(994, Config::default()).unwrap();
        let p = &mut g.players[0];
        let c = p.career.as_mut().unwrap();
        c.stage = 4;
        c.plan.chaos = (id == 97).then_some(Chaos::Egg);
        c.plan.egg = Some(1);
        c.bag.clear();
        p.gift_pick(id);
        let before = p.gold;
        for _ in 0..5 {
            p.gift_battle(Counters::default(), Some(true), 0);
        }
        assert_eq!(p.gold, before);
        for _ in 0..3 {
            p.gift_battle(Counters::default(), None, 0);
        }
        assert_eq!(p.gold, before + 88);
        assert_eq!(p.career.as_ref().unwrap().bag, [11]);
    }
    let mut g = Game::season(94, Config::default()).unwrap();
    let p = &mut g.players[0];
    p.gift_pick(97);
    assert_eq!(
        p.career.as_ref().unwrap().pending_rewards,
        ["chaos_outcome"]
    );
}

#[test]
fn prize_overrides_reject_wrong_stage_row_and_card() {
    for config in [
        r#"{"seats":[{"egg":1}]}"#,
        r#"{"seats":[{"picks":[null,null,116],"egg":9}]}"#,
        r#"{"seats":[{"picks":[190,null,null],"packs":[0,null,null]}]}"#,
        r#"{"seats":[{"picks":[190,null,null],"packs":[null,12,null]}]}"#,
        r#"{"seats":[{"picks":[null,178,null],"bonus_gold":178}]}"#,
        r#"{"seats":[{"picks":[196,null,null],"rolls":[{"id":196,"faces":[1,2],"stage":2}]}]}"#,
        r#"{"seats":[{"picks":[null,171,null],"rolls":[{"id":171,"faces":[6,2,7],"stage":3}]}]}"#,
    ] {
        let c: Config = serde_json::from_str(config).unwrap();
        assert!(c.check().is_err(), "{config}");
    }
}

#[test]
fn nine_non_unique_traits_include_one_member_tiers_and_exclude_uniques() {
    use crate::study::lineup::active_mask;
    // Three externally described example boards, with no emblems or Collab.
    for (keys, groups) in [
        (
            [88, 60, 34, 40, 41, 45, 26, 59, 8],
            [1, 4, 6, 8, 13, 16, 17, 20, 25],
        ),
        (
            [88, 60, 34, 40, 41, 45, 26, 21, 87],
            [1, 4, 6, 8, 16, 17, 19, 20, 25],
        ),
        (
            [88, 55, 62, 60, 40, 41, 23, 26, 44],
            [1, 4, 6, 8, 11, 17, 20, 21, 25],
        ),
    ] {
        let mut g = special_board(&keys);
        let p = &mut g.players[0];
        let c = p.career.as_mut().unwrap();
        c.collab = 1;
        let mask = active_mask(&crate::rules::counts(&p.board), 0);
        assert_eq!(
            mask,
            groups.into_iter().fold(0_u32, |a, bit| a | (1 << bit))
        );
        p.level = 8;
        p.deployment();
        assert!(!p.unlocked[92]);
        p.level = 9;
        p.deployment();
        p.deployment();
        assert!(p.unlocked[92]);
        assert_eq!(p.pending.iter().filter(|&&n| n == 92).count(), 1);
    }
    let mut g = special_board(&[88, 55, 62, 60, 40, 41, 23, 26, 26]);
    let p = &mut g.players[0];
    p.career.as_mut().unwrap().collab = 1;
    p.level = 9;
    p.deployment();
    assert!(!p.unlocked[92]);
}

#[test]
fn jazz_counts_one_active_collaboration_from_distinct_holders() {
    use crate::combat::Model;
    use crate::study::lineup::{active_total, Lineup};
    for (last, bonus) in [(26, 1), (12, 0)] {
        let mut g = special_board(&[34, 40, 3, 12, last]);
        let p = &mut g.players[0];
        let c = p.career.as_mut().unwrap();
        c.collab = 10;
        let gear = vec![vec![]; p.board.len()];
        let choices = c.choices(&p.board, &gear, p.level);
        let groups = crate::rules::counts(&p.board);
        let n = active_total(&groups, 0, &p.board, 0);
        let live = Lineup::from(&p.board, &gear, Model::Calibrated, &groups, choices);
        assert_eq!(live.jazz_amp, 100 * (n + bonus) as i32);
        assert_eq!(live.jazz_health, live.jazz_amp);
    }
}

#[test]
fn star_quest_uses_only_matching_holders_not_their_unequipped_copies() {
    let mut g = special_board(&[8, 0, 0]);
    let p = &mut g.players[0];
    p.level = 7;
    p.board[0].1 = 3;
    p.board[1].1 = 3;
    p.career.as_mut().unwrap().board[2].items.push(55);
    p.deployment();
    assert!(!p.unlocked[63]);
    p.board[2].1 = 2;
    p.deployment();
    assert!(p.unlocked[63]);
}

#[test]
fn alistar_requires_the_exact_component_on_the_right_role() {
    for (key, item, level, eligible) in [
        (14, 7, 7, false),
        (14, 26, 7, false),
        (0, 8, 7, false),
        (14, 8, 6, false),
        (14, 8, 7, true),
        (13, 8, 7, true),
    ] {
        let mut g = special_board(&[key]);
        let p = &mut g.players[0];
        p.level = level;
        p.career.as_mut().unwrap().board[0].items.push(item);
        p.deployment();
        assert_eq!(p.unlocked[50], eligible, "{key} {item} {level}");
    }
}

#[test]
fn rakan_counts_combats_after_level_eight_separately_from_the_economy() {
    for (sign, limit) in [(1, 4), (-1, 3)] {
        let mut g = special_board(&[0]);
        let p = &mut g.players[0];
        p.career
            .as_mut()
            .unwrap()
            .account
            .pick(158, 2, 0, 0, &mut Random::seed(&[33]))
            .unwrap();
        let r = crate::combat::ResultData {
            signed: sign,
            contributions: vec![(0, 0); 2],
            summary: vec![(10, 0); 2],
            ticks: 8,
            frames: vec![],
            counters: Default::default(),
            progress: vec![],
            summons: vec![],
            draw_loss: 0,
        };
        p.level = 7;
        p.pvp(&r, false, 1);
        assert_eq!(p.high, 0);
        p.level = 8;
        for n in 1..=limit {
            p.pvp(&r, false, 1);
            assert_eq!(p.streak, sign * (n + 1) * 2);
            assert_eq!(p.high, sign * n);
            assert_eq!(p.unlocked[91], n == limit);
        }
    }
}

#[test]
fn offer_snapshot_counts_owned_copies_and_only_eligible_deployed_holders() {
    let mut g = special_board(&[51, 74, 6, 6, 2, 16]);
    let p = &mut g.players[0];
    p.board[2].1 = 2;
    p.bench.clear();
    let c = p.career.as_mut().unwrap();
    c.bench.clear();
    c.board[4].items = vec![17, 19];
    let state = p.offer_position();
    let valid = |id, stage, position: &crate::season::requirements::Position| {
        crate::season::catalog::card(id)
            .unwrap()
            .can_offer(stage, &[], None, Some(position))
    };
    assert!(valid(79, 4, &state));
    assert!(valid(254, 4, &state));
    assert_eq!((state.kda_stars, state.groups[10]), (2, 1));
    assert!(!valid(113, 3, &state));
    assert!(!valid(44, 4, &state));
    assert!(valid(292, 3, &state));
    for id in [29, 306, 307] {
        assert!(valid(id, 4, &state));
    }
    let c = p.career.as_mut().unwrap();
    c.board[4].items.pop();
    c.board[5].items.push(50);
    c.bench.push(Default::default());
    p.bench.push(Piece(6, 2, -1, vec![]));
    let state = p.offer_position();
    assert!(valid(113, 3, &state));
    assert_eq!(state.same, 7);
    assert!(valid(44, 4, &state) && valid(45, 3, &state));
    assert!(valid(29, 3, &state) && !valid(29, 4, &state));
    p.board[1].0 = 51;
    p.board[5].0 = 2;
    let state = p.offer_position();
    assert!(!valid(79, 4, &state) && !valid(254, 4, &state));
    assert_eq!(state.gated, 1);
    assert!(!state.managers);
    let g = special_board(&[8, 17, 45, 59, 59]);
    let p = &g.players[0];
    assert_eq!(p.offer_position().shared, 4);
    assert!(valid(336, 3, &p.offer_position()));
    let g = special_board(&[8, 17, 45, 45, 45]);
    assert!(!valid(336, 3, &g.players[0].offer_position()));
}

#[test]
fn paid_reward_debits_gold_once_and_enters_the_normal_effect_path() {
    let mut cfg = Config {
        seats: vec![Plan {
            picks: [None, Some(164), Some(320)],
            bonus_augment: Some(99),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut g = Game::season(379, cfg.clone()).unwrap();
    g.players[0].gold = 8;
    g.start_season_round(3, 2);
    let p = &mut g.players[0];
    assert_eq!(p.legal(), [player::UPGRADE]);
    p.act(player::UPGRADE, &mut g.stock);
    assert_eq!(p.gold, 21);
    let c = p.career.as_ref().unwrap();
    assert_eq!(c.account.cards(), [164, 99]);
    assert!(c.pending_rewards.is_empty());
    assert_eq!(c.tracks.iter().map(|a| a.id).collect::<Vec<_>>(), [164, 99]);
    check_state(&g);
    let mut g = Game::season(379, cfg.clone()).unwrap();
    g.players[0].gold = 7;
    g.start_season_round(3, 2);
    assert!(g.players[0].upgrades.is_empty());
    assert_eq!(
        g.players[0].career.as_ref().unwrap().pending_rewards,
        ["ineligible_pick:164"]
    );
    for bad in [96, 203, 191, 178, 164] {
        cfg.seats[0].bonus_augment = Some(bad);
        assert!(cfg.check().is_err(), "{bad}");
    }
}

#[test]
fn only_the_recipient_sees_the_shifted_offers() {
    let mut g = Game::season(
        530,
        Config {
            tiers: Some([Tier::Gold; 3]),
            seats: vec![Plan {
                picks: [Some(95), None, None],
                bonus_augment: Some(68),
                ..Default::default()
            }],
            ..Default::default()
        },
    )
    .unwrap();
    g.start_season_round(2, 1);
    let p = &mut g.players[0];
    let before = p.gold;
    p.act(player::UPGRADE, &mut g.stock);
    assert_eq!(p.gold, before + 3 + 24);
    let table = |g: &Game, seat: usize| {
        g.players[seat]
            .career
            .as_ref()
            .unwrap()
            .offers
            .visible
            .iter()
            .map(|&id| crate::season::catalog::card(id).unwrap().tier)
            .collect::<Vec<_>>()
    };
    g.start_season_round(3, 2);
    assert_eq!(table(&g, 0), [Tier::Silver; 3]);
    assert_eq!(table(&g, 1), [Tier::Gold; 3]);
    g.start_season_round(4, 2);
    assert_eq!(table(&g, 0), [Tier::Gold; 3]);
}

#[test]
fn recombobulator_keeps_fitted_items_and_grants_two_removers() {
    let mut g = Game::season(
        225,
        Config {
            seats: vec![Plan {
                picks: [None, Some(14), None],
                ..Default::default()
            }],
            ..Default::default()
        },
    )
    .unwrap();
    g.start_season_round(3, 2);
    let p = &mut g.players[0];
    let key = p.board[0].0;
    let source = g.stock[key];
    let c = p.career.as_mut().unwrap();
    c.board[0].items = vec![17];
    c.bag = vec![3];
    p.act(player::UPGRADE, &mut g.stock);
    let c = p.career.as_ref().unwrap();
    assert_eq!(c.account.free_rolls, 3);
    assert_eq!(g.stock[key], source + 1);
    assert_eq!(RULES.units[p.board[0].0].cost, 2);
    assert_eq!(c.board[0].items, [17]);
    assert_eq!(c.bag, [3, 141, 141]);
    assert_eq!(c.account.cards(), [14]);
    check_state(&g);
}

#[test]
fn sampled_chaos_selects_one_19_1_row_and_uses_the_existing_claim_path() {
    use crate::season::windfalls::Chaos;
    let mut seen = [0; 9];
    for seed in 0..128 {
        let mut g = Game::season(seed, Config::tables()).unwrap();
        let p = &mut g.players[0];
        p.career.as_mut().unwrap().stage = 4;
        let old = p.gold;
        p.gift_pick(97);
        let c = p.career.as_ref().unwrap();
        let what = c.windfalls.chaos.unwrap();
        seen[Chaos::DRAW.iter().position(|&x| x == what).unwrap()] += 1;
        assert!(c.pending_rewards.is_empty());
        let left = c.tracks.iter().find(|a| a.id == 97).unwrap().remaining;
        assert_eq!(left, if what == Chaos::Egg { 11 } else { 0 });
        match what {
            Chaos::Gold => assert_eq!(p.gold, old + 58),
            Chaos::Rolls => assert_eq!(c.account.free_rolls, 40),
            Chaos::Golem => panic!("no weight in 19.1 table"),
            _ => (),
        }
    }
    assert!(seen.into_iter().all(|n| n > 0));
    let mut g = Game::season(447, Config::tables()).unwrap();
    let p = &mut g.players[0];
    p.career.as_mut().unwrap().plan.chaos = Some(Chaos::Experience);
    p.gift_pick(97);
    assert_eq!(
        p.career.as_ref().unwrap().windfalls.chaos,
        Some(Chaos::Experience)
    );
}

#[test]
fn cloning_pays_shop_cost_or_draws_one_card_only_after_player_combat() {
    let mut g = special_board(&[49, 49]);
    let p = &mut g.players[0];
    p.gift_pick(133);
    let before = p.gold;
    p.gift_battle(Default::default(), None, 0);
    assert_eq!(p.gold, before);
    p.gift_battle(Default::default(), Some(false), 0);
    assert_eq!(p.gold, before + 4);
    assert!(p.career.as_ref().unwrap().draws.is_empty());
    let mut g = special_board(&[0, 15, 49]);
    let p = &mut g.players[0];
    p.gift_pick(133);
    p.gift_battle(Default::default(), Some(true), 0);
    let c = p.career.as_ref().unwrap();
    assert_eq!(c.draws.len(), 1);
    assert!(matches!(c.draws[0], rewards::Draw::Specific(0 | 15 | 49)));
}

fn receive_augment(p: &mut Player, id: u16, stage: usize) {
    let c = p.career.as_mut().unwrap();
    c.account.pick(id, stage, 50, 0, &mut c.cards).unwrap();
    p.gift_pick(id);
}

fn flat_grants(p: &Player, side: &seat::Side) -> Vec<i32> {
    use crate::study::{
        benefits::{Grants, Roster},
        Model,
    };
    let counts = side
        .choices
        .feature
        .grouped(&p.board, &side.gear, Model::Calibrated);
    let r = Roster::new(
        &p.board,
        &side.gear,
        &side.tags,
        &side.history,
        side.choices,
        Default::default(),
        counts,
    );
    p.board
        .iter()
        .enumerate()
        .map(|(i, u)| Grants::for_unit(&r, i, &RULES.units[u.0], &side.gear[i]).flat)
        .collect()
}

#[test]
fn cooking_credits_the_prior_tile_once_and_persists_through_merges() {
    let mut g = special_board(&[6, 7, 19, 33]);
    let p = &mut g.players[0];
    receive_augment(p, 119, 2);
    p.board[3].2 = 26;
    let c = p.career.as_mut().unwrap();
    assert_eq!(c.bag, [10]);
    c.board[0].items = vec![9, 10];
    c.board[2].items = vec![50];
    c.board[3].items = vec![69]; // uncraftable
    let start = p.season_lineup();
    assert_eq!(flat_grants(p, &start), [0, 0, 0, 0]);
    p.cooking_round();
    p.board[1].2 = 27;
    let snapshot = p.season_lineup();
    assert_eq!(flat_grants(p, &snapshot), [0, 140, 0, 0]);
    let ghost = p.season_lineup();
    assert_eq!(flat_grants(p, &ghost), [0, 140, 0, 0]);
    p.act(38, &mut g.stock);
    p.receive(7);
    p.receive(7);
    assert_eq!(p.bench[0].1, 2);
    p.act(28, &mut g.stock);
    let snapshot = p.season_lineup();
    assert_eq!(flat_grants(p, &snapshot), [0, 0, 0, 140]);
    p.act(12, &mut g.stock);
    p.receive(7);
    p.act(28, &mut g.stock);
    let snapshot = p.season_lineup();
    assert_eq!(flat_grants(p, &snapshot), [0; 4]);
}

#[test]
fn fourcing_follows_the_actual_draw_across_stock_delay_swaps_and_sale() {
    let mut g = special_board(&[6, 7]);
    let p = &mut g.players[0];
    receive_augment(p, 231, 3);
    let mut pool = [0; 94];
    p.distribute(&mut pool);
    assert_eq!(p.career.as_ref().unwrap().draws, [rewards::Draw::Fourcing]);
    let key = RULES
        .units
        .iter()
        .find(|s| s.cost == 4 && !s.gated)
        .unwrap()
        .key;
    pool[key] = 1;
    p.distribute(&mut pool);
    assert_eq!(pool[key], 0);
    assert_eq!(p.season_lineup().history.four_cost_cell, None);
    p.receive(key);
    p.act(29, &mut pool);
    assert_eq!(p.season_lineup().history.four_cost_cell, None);
    p.act(47, &mut pool);
    p.career.as_mut().unwrap().board[0].items = vec![14, 15];
    let snapshot = p.season_lineup();
    assert_eq!(snapshot.history.four_cost_cell, Some(p.board[0].2));
    assert_eq!(flat_grants(p, &snapshot), [200; 3]);
    p.receive(key);
    let snapshot = p.season_lineup();
    assert_eq!(flat_grants(p, &snapshot), [200; 2]);
    let j = p.board.iter().position(|u| u.0 == key).unwrap();
    p.act(9 + j, &mut pool);
    assert_eq!(p.season_lineup().history.four_cost_cell, None);
    assert_eq!(pool[key], 3);
}

#[test]
fn temporary_loadouts_are_limited_to_two_eligible_active_recipients() {
    let mut g = special_board(&[6, 7, 19, 39, 33]);
    let p = &mut g.players[0];
    receive_augment(p, 113, 3);
    p.board[0].1 = 2;
    p.board[1].1 = 3;
    p.board[3].1 = 4;
    let c = p.career.as_mut().unwrap();
    c.board[3].items = vec![1, 2, 3];
    c.board[4].items = vec![50];
    let before = c.board.clone();
    for _ in 0..8 {
        let snap = p.season_lineup();
        assert_eq!(snap.history.running_wild, [1, 0]);
        assert_eq!(
            snap.gear.iter().map(Vec::len).collect::<Vec<_>>(),
            [1, 1, 0, 3, 1]
        );
        assert_eq!(flat_grants(p, &snap), [30, 30, 0, 0, 0]);
        assert_eq!(p.career.as_ref().unwrap().board, before);
    }
    p.board[4].1 = 4;
    assert_eq!(p.season_lineup().history.running_wild, [4, 1]);
}

#[test]
fn shared_trait_is_pinned_to_the_original_emblem_even_after_removal() {
    let mut g = special_board(&[0, 1]);
    let p = &mut g.players[0];
    receive_augment(p, 227, 2);
    let c = p.career.as_mut().unwrap();
    let emblem = c.bag.pop().unwrap();
    let group = crate::season::items::item(emblem)
        .unwrap()
        .gear
        .unwrap()
        .group()
        .unwrap() as u8;
    c.bag.push(if emblem == 50 { 51 } else { 50 });
    assert_eq!(p.season_lineup().history.shared_trait, Some(group));
}

#[test]
fn golden_dragon_requires_an_extra_slot_both_on_field_and_bench() {
    let mut g = special_board(&[6, 7]);
    let p = &mut g.players[0];
    p.level = 2;
    receive_augment(p, 117, 3);
    assert!(!p.legal().contains(&seat::USE_ITEM));
    p.level = 3;
    assert!(p.legal().contains(&seat::USE_ITEM));
    p.act(seat::USE_ITEM, &mut g.stock);
    assert_eq!(p.squad_used(), 3);
    let snap = p.season_lineup();
    assert_eq!(flat_grants(p, &snap), [600, 0]);
    p.act(37, &mut g.stock);
    assert_eq!(p.squad_used(), 1);
    p.level = 2;
    assert!(!p.legal().contains(&28));
    assert!(p.legal().contains(&47));
    p.act(47, &mut g.stock);
    assert_eq!(p.squad_used(), 2);
    assert!(!p.legal().contains(&28));
}

fn special_board(keys: &[usize]) -> Game {
    let mut g = Game::season(343, Config::default()).unwrap();
    let p = &mut g.players[0];
    p.level = 6;
    p.xp = 0;
    p.board = keys
        .iter()
        .enumerate()
        .map(|(i, &k)| Piece(k, 1, i as i32, vec![]))
        .collect();
    let c = p.career.as_mut().unwrap();
    c.stage = 4;
    c.board = vec![Holder::default(); keys.len()];
    c.bag.clear();
    p.planning_rewards();
    g
}
#[test]
fn feature_activates_once_per_seat_and_only_while_deployed() {
    let mut g = special_board(&[93, 4, 27]);
    let p = &mut g.players[0];
    assert!(!p.active_remix());
    assert!((528..533).all(|i| p.legal().contains(&i)));
    p.act(532, &mut g.stock);
    assert!((528..533).all(|i| !p.legal().contains(&i)));
    assert!(p.active_remix());
    assert!(p.legal().contains(&prizes::FLIP));
    p.act(prizes::FLIP, &mut g.stock);
    let _ = p.season_lineup();
    assert_eq!(p.career.as_ref().unwrap().true_members, 3);
    p.act(37, &mut g.stock);
    assert!(!p.active_remix());
    let mut g = special_board(&[93, 0, 12]);
    let p = &mut g.players[0];
    p.career.as_mut().unwrap().bag.push(150);
    assert!(!p.legal().contains(&seat::USE_ITEM));
    p.act(529, &mut g.stock);
    assert!(p.legal().contains(&seat::USE_ITEM));
    p.act(seat::USE_ITEM, &mut g.stock);
    assert!(p.career.as_ref().unwrap().bag.is_empty());
    let _ = p.season_lineup();
    assert_eq!(p.career.as_ref().unwrap().ionic_members, 3);
}
#[test]
fn manager_threshold_pays_once_and_recruits_wait_for_stock() {
    for (id, stage, limit) in [(212, 3, 35), (213, 4, 25)] {
        let mut g = special_board(&[51, 58]);
        let p = &mut g.players[0];
        let c = p.career.as_mut().unwrap();
        c.account.pick(id, stage, 0, 0, &mut c.cards).unwrap();
        let gold = p.gold;
        for value in [limit - 1, 2, 3] {
            p.gift_battle(
                Counters {
                    spotlight_gold: value,
                    ..Default::default()
                },
                Some(true),
                0,
            );
            let c = p.career.as_ref().unwrap();
            assert_eq!(c.bag.len(), usize::from(value < 5));
        }
        let c = p.career.as_ref().unwrap();
        assert_eq!(c.bag, [36]);
        assert_eq!(p.gold - gold, limit + 4);
        assert_eq!(c.draws, [rewards::Draw::Specific(74)]);
        g.players[1].board = vec![Piece(8, 1, 0, vec![]), Piece(28, 3, 4, vec![])];
        g.queue_recruits(0, 1, 2);
        assert_eq!(g.players[0].career.as_ref().unwrap().draws.len(), 2);
        g.stock[28] = 0;
        g.players[0].distribute(&mut g.stock);
        assert_eq!(
            g.players[0].career.as_ref().unwrap().draws,
            [rewards::Draw::Specific(28)]
        );
        g.stock[28] = 1;
        g.players[0].distribute(&mut g.stock);
        assert_eq!(g.stock[28], 0);
        assert!(g.players[0].bench.iter().any(|p| p.0 == 28 && p.1 == 1));
    }
}
#[test]
fn both_sides_bank_only_their_own_artifact_progress() {
    use crate::study::progress::{ArtifactIncome, Progress};
    let mut g = special_board(&[6]);
    let p = &mut g.players[0];
    p.career.as_mut().unwrap().board[0].items = vec![80];
    let r = crate::combat::ResultData {
        signed: 1,
        contributions: vec![(0, 0); 2],
        summary: vec![(1, 0); 2],
        ticks: 10,
        frames: vec![],
        counters: Default::default(),
        progress: (0..2)
            .map(|unit| Progress {
                unit,
                hats: Some(11 + unit as u16),
                artifact_gold: Some(ArtifactIncome {
                    gambler: 2,
                    collector: unit as u16,
                    mail: 1,
                }),
                ..Default::default()
            })
            .collect(),
        summons: vec![],
        draw_loss: 0,
    };
    let before = p.gold;
    p.artifact_rewards(&r, 0);
    assert_eq!(p.gold, before + 3);
    assert_eq!(p.season_lineup().history.units[0].hats, Some(11));
    p.artifact_rewards(&r, 1);
    assert_eq!(p.gold, before + 7);
    assert_eq!(p.season_lineup().history.units[0].hats, Some(12));
    let c = p.career.as_mut().unwrap();
    c.bag = vec![141];
    c.board[0].apply(6, &mut c.bag, 0, &mut c.items).unwrap();
    assert_eq!(c.board[0].hats, 0);
    assert_eq!(p.season_lineup().history.units[0].hats, None);
}

fn settle_synthetic(p: &mut Player, signed: i32) {
    let n = p.board.len();
    let r = crate::combat::ResultData {
        signed,
        contributions: vec![(0, 0); n + 1],
        summary: vec![(10, 0); n + 1],
        ticks: 8,
        frames: vec![],
        counters: Default::default(),
        progress: vec![],
        summons: vec![],
        draw_loss: 0,
    };
    p.settle_career(&r, false, n, 1, false);
    p.gift_battle(Counters::default(), Some(signed > 0), 0);
}

#[test]
fn bias_selectors_follow_distinct_deployed_members_and_support_guests() {
    let mut g = special_board(&[3, 9, 18, 41, 93]);
    let p = &mut g.players[0];
    p.career.as_mut().unwrap().plan.heart_guest = true;
    assert!(p.legal().contains(&choices::FIRST));
    assert!(!p.legal().contains(&choices::SECOND));
    p.act(choices::FIRST, &mut g.stock);
    assert!(!p.legal().contains(&choices::SECOND));
    assert!(p.legal().contains(&(choices::SECOND + 4)));
    p.act(choices::SECOND + 4, &mut g.stock);
    let v = p.season_lineup();
    assert!(v.choices.selected(3) && v.choices.selected(93));
    assert!(!v.choices.selected(9));
    assert!(!p.legal().iter().any(|&id| (810..866).contains(&id)));
    p.act(37, &mut g.stock);
    assert!(p.legal().contains(&choices::FIRST));
    p.act(choices::FIRST, &mut g.stock);
    let v = p.season_lineup();
    assert!(v.choices.selected(9) && !v.choices.selected(93));
}

#[test]
fn beast_activation_is_permanent_and_does_not_duplicate_xp_on_refit() {
    let mut g = special_board(&[64, 65, 76, 77, 1]);
    let p = &mut g.players[0];
    p.hp = 95;
    assert_eq!(p.legal(), [seat::PICK_ITEM, seat::PICK_ITEM + 1]);
    p.act(seat::PICK_ITEM + 1, &mut g.stock);
    assert!(p.legal().contains(&seat::USE_ITEM));
    assert!(!p.legal().contains(&(seat::USE_ITEM + 4)));
    p.act(seat::USE_ITEM, &mut g.stock);
    assert_eq!(p.xp, 19);
    p.career.as_mut().unwrap().bag.push(141);
    for _ in 0..2 {
        p.act(seat::USE_ITEM, &mut g.stock);
    }
    assert_eq!(p.xp, 19);
    settle_synthetic(p, -2);
    settle_synthetic(p, 2);
    assert_eq!(p.xp, 23);
    assert_eq!(p.career.as_ref().unwrap().selectors.losses, 0);
    settle_synthetic(p, -2);
    assert!(p.hp > 0);
    settle_synthetic(p, -2);
    assert_eq!(p.hp, 0);
}
#[test]
fn fifth_level_ten_win_unlocks_eleven_and_both_markets_are_bounded() {
    let mut g = special_board(&[64, 65, 76, 77, 43]);
    let p = &mut g.players[0];
    p.act(seat::PICK_ITEM + 1, &mut g.stock);
    p.act(seat::USE_ITEM, &mut g.stock);
    p.level = 10;
    p.xp = 0;
    for n in 1..=4 {
        settle_synthetic(p, 5);
        assert_eq!((p.level, p.xp), (10, 200 * n));
    }
    settle_synthetic(p, 5);
    assert_eq!((p.level, p.xp), (11, 0));
    for _ in 0..2 {
        settle_synthetic(p, -3);
    }
    assert!(p.hp > 0);
    g.refresh(&mut [0]);
    assert!(g.players[0].shop.iter().any(Option::is_some));
}
#[test]
fn scroll_rolls_stay_temporary_and_horn_returns_on_benching() {
    let mut g = special_board(&[64, 65, 76, 77, 34]);
    let p = &mut g.players[0];
    p.act(seat::PICK_ITEM, &mut g.stock);
    assert_eq!(p.career.as_ref().unwrap().bag, [174, 167]);
    p.act(seat::USE_ITEM + 4, &mut g.stock);
    p.act(seat::USE_ITEM, &mut g.stock);
    for flag in [false, true, false] {
        p.career.as_mut().unwrap().selectors.neutral = flag;
        let v = p.season_lineup();
        assert_eq!(v.gear[0].len(), 1);
        assert_eq!(v.gear[4].contains(&crate::combat::Gear::Horn), !flag);
        assert_eq!(p.career.as_ref().unwrap().board[0].items, [167]);
    }
    p.act(41, &mut g.stock);
    p.planning_rewards();
    assert_eq!(p.career.as_ref().unwrap().bag, [174]);
    assert!(p.career.as_ref().unwrap().bench[0].items.is_empty());
    p.career.as_mut().unwrap().selectors.meeps = 2;
    for _ in 0..2 {
        assert!(p.legal().contains(&choices::SELL_MEEP));
        p.act(choices::SELL_MEEP, &mut g.stock);
    }
    assert_eq!(p.xp, 2);
    assert!(!p.legal().contains(&choices::SELL_MEEP));
}

fn game_event(which: u16) -> Game {
    Game::season(
        71,
        Config {
            encounter: Some(which),
            ..setup()
        },
    )
    .unwrap()
}

#[test]
fn crescendo_and_tour_control_all_three_drafts_and_starter_stock() {
    let stages = [2, 3, 4];
    let g = game_event(1);
    assert_eq!(
        stages.map(|s| g.profile.as_ref().unwrap().tier(s)),
        [Some(Tier::Silver), Some(Tier::Gold), Some(Tier::Prismatic)]
    );
    let g = game_event(22);
    assert_eq!(
        stages.map(|s| g.profile.as_ref().unwrap().tier(s)),
        [Some(Tier::Prismatic); 3]
    );
    check_state(&g);
    for p in &g.players {
        assert_eq!(p.bench.len(), 3);
        for (i, v) in p.bench.iter().enumerate() {
            assert_eq!(RULES.units[v.0].cost, 1);
            assert!(crate::season::encounters::TOURS
                .iter()
                .any(|&k| RULES.units[v.0].has(k)));
            assert!(p.bench[..i].iter().all(|a| a.0 != v.0));
        }
    }
}

#[test]
fn component_anvils_and_the_extra_refresh_are_consumed_once_each() {
    let mut g = game_event(11);
    let c = g.players[0].career.as_mut().unwrap();
    for _ in 0..2 {
        assert!(c.armory.pick(0, &mut c.rewards).is_some());
    }
    assert!(c.armory.choices.is_empty());
    let mut g = game_event(7);
    g.start_season_round(2, 1);
    let c = g.players[0].career.as_mut().unwrap();
    let mut seen = c.offers.visible.clone();
    for _ in 0..2 {
        for i in 0..3 {
            c.offers.replace(i).unwrap();
            let id = c.offers.visible[i];
            assert!(!seen.contains(&id));
            seen.push(id);
        }
    }
    for i in 0..3 {
        assert!(c.offers.replace(i).is_err());
    }
}

#[test]
fn subscriptions_use_one_lobby_schedule_and_never_pay_on_other_rounds() {
    for which in [13, 23] {
        let mut g = game_event(which);
        let cfg = g.profile.as_ref().unwrap();
        let mut total = 0;
        for s in 2..=8 {
            if s <= 7 {
                total += if which == 13 {
                    cfg.gold_subscription[s - 2].unwrap()
                } else {
                    s as i32 + 2
                };
            }
            for p in &mut g.players {
                for n in 1..=7 {
                    p.encounter_round(cfg, s, n);
                }
                let c = p.career.as_ref().unwrap();
                assert_eq!(c.subscription_paid, total);
                assert_eq!(c.account.free_rolls, if which == 23 { total } else { 0 });
                assert_eq!(p.gold, if which == 13 { total } else { 0 });
            }
        }
    }
}

#[test]
fn attraction_reserves_an_item_holder_until_late_stage_four() {
    let mut g = game_event(18);
    check_state(&g);
    let (key, item) = g.players[0].career.as_ref().unwrap().attraction.unwrap();
    assert_eq!(RULES.units[key].cost, 5);
    assert!(crate::season::armory::recommended(key).contains(&item));
    let cfg = g.profile.as_ref().unwrap();
    g.players[0].encounter_round(cfg, 4, 5);
    g.players[0].distribute(&mut g.stock);
    assert!(g.players[0].bench.is_empty());
    for _ in 0..2 {
        g.stock[key] -= 1;
        g.players[0].receive(key);
    }
    g.players[0].encounter_round(cfg, 4, 6);
    g.players[0].distribute(&mut g.stock);
    assert_eq!(g.players[0].bench[0].1, 2);
    assert_eq!(g.players[0].career.as_ref().unwrap().bench[0].items, [item]);
    check_state(&g);
    g.release(1, true);
    check_state(&g);
}

#[test]
fn scuttle_panels_replace_the_enemy_and_capture_is_passive() {
    use crate::season::scuttle::Panel;
    let cfg = Config {
        encounter: Some(25),
        scuttle_waves: vec![vec![Panel {
            cell: 3,
            health: 1,
            armor: 0,
            resist: 0,
        }]],
        ..setup()
    };
    let mut a = Game::season(17, cfg.clone()).unwrap();
    let mut b = Game::season(17, cfg.clone()).unwrap();
    let mut first = false;
    while !a.done() && a.round() < (2, 1) {
        let ids = a
            .ready()
            .into_iter()
            .map(|i| a.choose(i, Policy::Baseline))
            .collect::<Vec<_>>();
        assert_eq!(b.ready(), a.ready());
        a.step(&ids, Capture::None).unwrap();
        let row = b.step(&ids, Capture::Frames).unwrap().unwrap();
        if !first && !row["fights"].as_array().unwrap().is_empty() {
            first = true;
            for v in row["fights"].as_array().unwrap() {
                assert_eq!(v[5][0]["kind"], "scuttle");
                assert_eq!(v[5][0]["max_hp"], 1);
                assert!(v[4][2].as_array().unwrap().is_empty());
            }
        }
        check_state(&a);
        for i in 0..8 {
            assert_eq!(a.observation(i), b.observation(i));
        }
    }
    assert!(first);
    for p in &a.players {
        let c = p.career.as_ref().unwrap();
        assert_eq!(c.scuttles.len(), 3);
        assert!(c.scuttles[0].observed_panel);
        assert_eq!(c.scuttles[0].hp, 0);
        assert!(!c.scuttles[1].observed_panel);
    }
    let mut bad = cfg;
    bad.scuttle_waves[0].push(Panel {
        cell: 3,
        health: 500,
        armor: 10,
        resist: 20,
    });
    assert!(bad.check().is_err());
    bad.scuttle_waves.resize(7, vec![]);
    bad.scuttle_waves[6] = std::mem::take(&mut bad.scuttle_waves[0]);
    bad.scuttle_waves[6][1].cell = 4;
    assert!(bad.check().is_err());
}

#[test]
fn four_real_combats_offer_exchange_without_spending_lifetime_unlock_credit() {
    let mut g = game_event(2);
    let p = &mut g.players[0];
    let c = p.career.as_mut().unwrap();
    c.true_members = 3;
    for t in 1..=8 {
        let c = p.career.as_mut().unwrap();
        c.quests.after_pvp_members(3, Counters::default(), 5, true);
        p.trait_prizes();
        if t % 4 != 0 {
            assert!(!p.legal().contains(&prizes::CASH_OUT));
            continue;
        }
        assert_eq!(p.legal(), [prizes::CASH_OUT, prizes::KEEP]);
        p.act(
            if t == 4 {
                prizes::KEEP
            } else {
                prizes::CASH_OUT
            },
            &mut g.stock,
        );
        let c = p.career.as_ref().unwrap();
        assert_eq!(c.quests.bling, if t == 4 { 160 } else { 0 });
        assert_eq!(c.quests.earned, 40 * t);
        assert!(!p.legal().contains(&prizes::KEEP));
    }
    let c = p.career.as_ref().unwrap();
    assert_eq!((c.prizes.saved, c.prizes.cashed), (1, 1));
    assert_eq!(c.prizes.received[0].threshold, 300);
    assert!(c.quests.unlocks(6).any(|v| v == 72));
    p.distribute(&mut g.stock);
    check_state(&g);
}

#[test]
fn active_members_gate_the_turntable_and_share_one_gift_clock() {
    let mut g = game_event(3);
    let p = &mut g.players[0];
    let c = p.career.as_mut().unwrap();
    g.stock[c.starter] += 1;
    p.board = vec![
        Piece(4, 1, 0, vec![]),
        Piece(27, 1, 1, vec![]),
        Piece(38, 1, 2, vec![]),
    ];
    c.board = vec![Holder::default(); 3];
    for piece in &p.board {
        g.stock[piece.0] -= 1
    }
    assert!(p.legal().contains(&prizes::FLIP));
    p.act(prizes::FLIP, &mut g.stock);
    let c = p.career.as_mut().unwrap();
    assert!(c.quests.b_side);
    c.ionic_members = 7;
    p.trait_prizes();
    assert_eq!(p.gold, 0);
    p.trait_prizes();
    assert_eq!(p.gold, 5);
    let c = p.career.as_ref().unwrap();
    assert_eq!(
        c.bag.iter().filter(|&&v| (150..=153).contains(&v)).count(),
        1
    );
    check_state(&g);
}

#[test]
fn late_hype_converts_equipped_and_unassigned_completed_items_only_once() {
    let mut g = game_event(1);
    let p = &mut g.players[0];
    p.progress.heat_x2 = 7500;
    let c = p.career.as_mut().unwrap();
    c.bag = vec![7, 15, 72, 141];
    c.board[0].items = vec![40];
    c.quests.totals.score = 1000000;
    p.trait_prizes();
    let c = p.career.as_ref().unwrap();
    assert_eq!(c.board[0].items, [130]);
    assert_eq!(&c.bag[..4], &[7, 105, 72, 140]);
    assert!(c.bag.contains(&142));
    assert!(!c.bag.contains(&141));
    assert_eq!(c.prizes.received.len(), 27);
    let snapshot = serde_json::to_value(c).unwrap();
    p.trait_prizes();
    assert_eq!(
        serde_json::to_value(p.career.as_ref().unwrap()).unwrap(),
        snapshot
    );
    p.distribute(&mut g.stock);
    check_state(&g);
}
