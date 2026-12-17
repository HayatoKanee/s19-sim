use super::*;

#[test]
fn small_squad_applies_only_to_active_bonuses_at_three_or_fewer_members() {
    let mut doc = sample();
    let o = &mut doc["openings"][0];
    o["left"] = json!([[9, 1, 0], [18, 1, 1], [41, 1, 2], [6, 1, 4]]);
    o["gear"] = json!([]);
    o["left_augments"] = json!(["small_squad"]);
    let prepared = |d: &Value| serde_json::from_value::<Batch>(d.clone()).unwrap();
    let frame = |d: &Value| {
        let b = prepared(d);
        b.validate(Model::Calibrated).unwrap()[0]
            .trace(Model::Calibrated, 0)
            .0
            .frames[0][3]
            .1
    };
    assert!(prepared(&doc).validate(Model::ClientV4).is_err());
    let mut plain = doc.clone();
    plain["openings"][0]["left_augments"] = json!([]);
    let extra = 75 * 225 / 100 - 75;
    assert_eq!(frame(&doc), frame(&plain) + extra);
    doc["openings"][0]["left"]
        .as_array_mut()
        .unwrap()
        .push(json!([9, 1, 5]));
    plain["openings"][0]["left"] = doc["openings"][0]["left"].clone();
    assert_eq!(frame(&doc), frame(&plain));
    doc["openings"][0]["left"][4] = json!([3, 1, 5]);
    plain["openings"][0]["left"] = doc["openings"][0]["left"].clone();
    assert_eq!(frame(&doc), frame(&plain));
}

#[test]
fn interactions_match_frozen_python_traces() {
    // Seed 0, tools.combat_reference. Include a two-member regen breakpoint,
    // both crit sources, layered shields, and a utility cast with no target.
    let mut doc = sample();
    let b = &mut doc["openings"][0];
    b["round"] = json!("3-2");
    b["left"] = json!([[51, 2, 21], [25, 2, 6], [9, 2, 5], [34, 1, 25]]);
    b["right"] = json!([[4, 2, 1], [22, 2, 20], [38, 2, 7], [76, 2, 27]]);
    b["gear"] = json!([]);
    for (index, items) in [
        ["shojin", "gauntlet", "infinity"],
        ["archangel", "nashor", "blue"],
        ["titan", "bramble", "bloodthirster"],
        ["horn", "gambler", "radiant_shojin"],
        ["sunfire", "crownguard", "sterak"],
        ["gunblade", "edge_of_night", "quicksilver"],
        ["evenshroud", "dragon_claw", "adaptive"],
        ["void_staff", "last_whisper", "flail"],
    ]
    .into_iter()
    .enumerate()
    {
        let side = if index < 4 { "left" } else { "right" };
        let cell = b[side][index % 4][2].clone();
        for item in items {
            let mut g = json!({"side":side,"cell":cell,"item":item});
            if item == "gambler" {
                g["gold"] = json!(34);
            }
            b["gear"].as_array_mut().unwrap().push(g);
        }
    }
    let mut batch: Batch = serde_json::from_value(doc).unwrap();
    for (model, expected, with_modifiers) in [
        (
            Model::ClientV4,
            "f6822cdaaf5a176a647abe664cb9363bd27ea06f0358639a01b725c66a97131f",
            "40a489c43cf35bbb099ffe29ac138ab8ba6b3d1356f4468b6db9731f8093b77b",
        ),
        (
            Model::Cadence,
            "154ba0c6dd722856a75beb18dae2cefb90436d3d0008a8166d845d3c698c3ae2",
            "e7dbbdbf577d12e8d74ae67587046eb3f6c76c3ed5495bf0f7a54cd5e32bf722",
        ),
        (
            Model::Approach,
            "be56dba60a65f18192f5b3611e4378bed6fa9491404347fa67a4fa1e2355dc27",
            "eea50cb357eaffb669a7517aed490411b8538e71427a83a6e0c34aea56d1895f",
        ),
    ] {
        for use_modifiers in [false, true] {
            let b = &mut batch.openings[0];
            b.left_augments.clear();
            b.right_augments.clear();
            if use_modifiers {
                b.left_augments = vec![
                    Augment::GroupHug,
                    Augment::TonsOfStats,
                    Augment::GlassCannonGold,
                ];
                b.right_augments =
                    vec![Augment::Espresso, Augment::PlotArmor, Augment::FocusedFire];
            }
            let board = &batch.validate(model).unwrap()[0];
            let (run, log) = board.trace(model, 0);
            let hits = log.contacts.iter().map(|h| h.compact()).collect::<Vec<_>>();
            let trace =
                serde_json::to_vec(&(run.signed, run.ticks, run.frames, log.casts, hits)).unwrap();
            assert_eq!(
                sha(&trace),
                if use_modifiers {
                    with_modifiers
                } else {
                    expected
                },
                "{model:?}"
            );
        }
    }
    batch.openings[0].left_augments.clear();
    batch.openings[0].right_augments.clear();
    let frozen = Frozen::build(Model::Cadence, &serde_json::to_vec(&batch).unwrap()).unwrap();
    let action = &frozen.predictions[0].units[3].cast;
    assert!(action.available > 0 && action.aim.is_none() && action.recipients.is_empty());
}

#[test]
fn badge_notes_do_not_activate_effects_and_wrong_selections_are_rejected() {
    let mut doc = sample();
    let run = |v: &Value| Frozen::build(Model::Calibrated, &serde_json::to_vec(v).unwrap());
    let baseline = run(&doc).unwrap();
    doc["openings"][0]["augments"] = json!([["tons_of_stats"], ["espresso"]]);
    assert_eq!(run(&doc).unwrap().predictions, baseline.predictions);
    doc["openings"][0]["left_augments"] = json!(["tons_of_stats"]);
    assert_ne!(run(&doc).unwrap().predictions, baseline.predictions);
    for v in [
        json!(["unknown"]),
        json!(["plot_armor", "plot_armor"]),
        json!(["ascension", "espresso", "plot_armor", "rare_collection"]),
    ] {
        doc["openings"][0]["left_augments"] = v;
        assert!(run(&doc).is_err());
    }
}

#[test]
fn explicit_evidence_is_required_for_conditional_items() {
    for tags in [
        vec!["horn"],
        vec!["gambler"],
        vec!["thief", "titan"],
        vec!["hand", "radiant_hand"],
        vec!["edge_of_night", "radiant_edge_of_night"],
        vec!["sterak", "radiant_sterak"],
    ] {
        let mut doc = sample();
        let gear = tags
            .iter()
            .map(|tag| json!({"side":"left","cell":2,"item":tag}))
            .collect::<Vec<_>>();
        doc["openings"][0]["gear"] = json!(gear);
        let batch: Batch = serde_json::from_value(doc).unwrap();
        assert!(batch.validate(Model::Calibrated).is_err(), "{tags:?}");
    }
    for (item, gold) in [
        ("gambler", json!(-1)),
        ("gambler", json!(null)),
        ("belt", json!(0)),
    ] {
        let mut doc = sample();
        doc["openings"][0]["gear"] = json!([{"side":"left","cell":2,"item":item,"gold":gold}]);
        assert!(Frozen::build(Model::ClientV4, &serde_json::to_vec(&doc).unwrap()).is_err());
    }
}

#[test]
fn emblem_counts_once_and_only_the_observed_bias_receives_its_bonus() {
    let mut doc = sample();
    let b = &mut doc["openings"][0];
    b["left"] = json!([[20, 1, 2], [9, 1, 3], [3, 1, 4]]);
    b["gear"] = json!([{"side":"left","cell":2,"item":"heartsteel"}]);
    let run = |v: &Value| -> Checked<ResultData> {
        let batch: Batch = serde_json::from_value(v.clone())?;
        Ok(batch.validate(Model::Calibrated)?[0]
            .trace(Model::Calibrated, 0)
            .0)
    };
    let base = run(&doc).unwrap();
    doc["openings"][0]["left_heart_bias"] = json!(20);
    let selected = run(&doc).unwrap();
    // Frontman adds 100 HP and scales the entire flat pool by 15%.
    // Sett's team contribution and the emblem grant precede that scaling.
    assert_eq!(base.frames[0][0].1, (950 + 100 + 75) * 115 / 100);
    assert_eq!(
        selected.frames[0][0].1,
        (950 + 100 + 75 + 75 * 125 / 100) * 115 / 100
    );
    assert_eq!(selected.frames[0][1..], base.frames[0][1..]);
    doc["openings"][0]["left_second_bias"] = json!(9);
    assert!(run(&doc).is_err());
    doc["openings"][0]["left"] = json!([[20, 1, 2], [9, 1, 3], [3, 1, 4], [41, 1, 6], [41, 1, 7]]);
    assert!(run(&doc).is_err());
    doc["openings"][0]["left"][4][0] = json!(18);
    assert!(run(&doc).is_ok());
    doc["openings"][0]["gear"] = json!([]);
    assert!(run(&doc).is_err());
}

#[test]
fn midcombat_components_stay_out_of_blind_inputs_and_follow_the_holder() {
    let mut doc = sample();
    let o = &mut doc["openings"][0];
    o["left"] = json!([[6, 2, 26]]);
    o["right"] = json!([[4, 2, 24], [8, 2, 22]]);
    o["gear"] = json!([]);
    o["gear_events"] = json!([
        {"side":"right","cell":22,"tick":5,"item":"belt"},
        {"side":"left","cell":26,"tick":3,"item":"belt"}
    ]);
    let read = |v: &Value| serde_json::from_value::<Batch>(v.clone()).unwrap();
    assert!(read(&doc).validate(Model::Calibrated).is_err());
    doc["openings"][0]["split"] = json!("retrospective");
    for model in [Model::ClientV4, Model::Approach, Model::Cadence] {
        assert!(read(&doc).validate(model).is_err());
    }
    let batch = read(&doc);
    let f = batch.validate(Model::Calibrated).unwrap()[0]
        .trace(Model::Calibrated, 0)
        .0
        .frames;
    assert_ne!(f[0][0].0, f[2][0].0);
    let mut plain = doc.clone();
    plain["openings"][0]["gear_events"] = json!([]);
    let g = read(&plain).validate(Model::Calibrated).unwrap()[0]
        .trace(Model::Calibrated, 0)
        .0
        .frames;
    for (i, t) in [(0, 3), (2, 5)] {
        assert_eq!(f[t - 1][i].1, g[t - 1][i].1);
        assert_eq!(f[t][i].1, g[t][i].1 + 150);
        assert_eq!(f[t + 1][i].1, g[t + 1][i].1 + 150);
    }
    assert_eq!(f[5][1].1, g[5][1].1);
    for (key, value) in [
        ("tick", json!(0)),
        ("tick", json!(181)),
        ("item", json!("warmog")),
        ("cell", json!(27)),
    ] {
        let mut bad = doc.clone();
        bad["openings"][0]["gear_events"][0][key] = value;
        assert!(read(&bad).validate(Model::Calibrated).is_err());
    }
    for items in [vec!["vest"], vec!["bramble", "warmog", "vow"]] {
        let mut bad = doc.clone();
        bad["openings"][0]["gear"] = json!(items
            .iter()
            .map(|g| json!({"side":"right","cell":22,"item":g}))
            .collect::<Vec<_>>());
        assert!(read(&bad).validate(Model::Calibrated).is_err());
    }
    let ev = &mut doc["openings"][0]["gear_events"];
    ev[0] = ev[1].clone();
    assert!(read(&doc).validate(Model::Calibrated).is_err());
}

#[test]
fn sheets_and_recorded_track_choices_are_checked_against_the_deployment() {
    let mut doc = sample();
    let o = &mut doc["openings"][0];
    o["left"] = json!([[4, 1, 0], [27, 1, 1], [38, 1, 2]]);
    o["right"] = json!([[15, 4, 0], [47, 1, 1]]);
    o["gear"] = json!([]);
    o["left_true_side"] = json!("b");
    o["right_augments"] = json!(["tibbers_i_cant_see_the_stage"]);
    let good = |d: &Value, m| {
        serde_json::from_value::<Batch>(d.clone())
            .unwrap()
            .validate(m)
            .is_ok()
    };
    assert!(good(&doc, Model::Calibrated));
    assert!(!good(&doc, Model::ClientV4));
    let mut bad = doc.clone();
    bad["openings"][0]["right_augments"] = json!([]);
    assert!(good(&bad, Model::Calibrated));
    assert!(!good(&bad, Model::ClientV4));
    bad["openings"][0]["right"][0][0] = json!(33);
    assert!(!good(&bad, Model::Calibrated));
    doc["openings"][0]["left"][2][0] = json!(1);
    assert!(!good(&doc, Model::Calibrated));
    doc["openings"][0]["left_true_side"] = Value::Null;
    assert!(serde_json::from_value::<Batch>(doc).is_err());
}

#[test]
fn ordered_additions_to_one_holder_cannot_duplicate_a_trait_or_overflow() {
    let mut doc = sample();
    let o = &mut doc["openings"][0];
    o["split"] = json!("retrospective");
    o["left"] = json!([[2, 1, 13], [15, 1, 4]]);
    o["right"] = json!([[15, 1, 5]]);
    o["gear"] = json!([{"side":"left","cell":13,"item":"choreographer_emblem"}]);
    o["gear_events"] = json!([
        {"tick":9,"side":"left","cell":13,"item":"arcanist_emblem"},
        {"tick":1,"side":"left","cell":13,"item":"morello"}
    ]);
    let good = |v: &Value| {
        serde_json::from_value::<Batch>(v.clone())
            .unwrap()
            .validate(Model::Calibrated)
            .is_ok()
    };
    assert!(good(&doc));
    let mut bad = doc.clone();
    bad["openings"][0]["gear_events"][0]["cell"] = json!(4);
    assert!(!good(&bad));
    let mut bad = doc.clone();
    bad["openings"][0]["gear_events"][0]["item"] = json!("morello");
    assert!(!good(&bad));
    let mut bad = doc.clone();
    bad["openings"][0]["gear_events"]
        .as_array_mut()
        .unwrap()
        .push(json!({"tick":12,"side":"left","cell":13,"item":"belt"}));
    assert!(!good(&bad));
    doc["openings"][0]["split"] = json!("prospective");
    assert!(!good(&doc));
}

#[test]
fn deployed_copies_use_free_local_cells_and_preserve_the_original_offsets() {
    let mut doc = sample();
    let o = &mut doc["openings"][0];
    o["left"] = json!([[91, 1, 3]]);
    o["right"] = json!([[91, 3, 4]]);
    o["gear"] = json!([]);
    o["left_copies"] = json!([27, 7]);
    o["right_copies"] = json!([0, 1, 2, 3, 5, 6, 7, 8, 9]);
    let b = serde_json::from_value::<Batch>(doc.clone()).unwrap();
    assert!(b.validate(Model::ClientV4).is_err());
    let a = b.validate(Model::Calibrated).unwrap()[0]
        .trace(Model::Calibrated, 0)
        .0;
    assert_eq!(a.frames[0].len(), 13);
    assert_eq!(a.frames[0][0].0, 31);
    assert_eq!(a.frames[0][1].0, 23);
    for h in a.summons {
        assert_eq!(h.born, Some(0));
        let p = h.cell.unwrap();
        if h.side == 0 {
            assert!([55, 35].contains(&p))
        } else {
            assert!([0, 1, 2, 3, 5, 6, 7, 8, 9].contains(&(27 - p)))
        }
    }
    for bad in [
        json!([0, 0]),
        json!([3]),
        json!([0, 1, 2]),
        json!([-1]),
        json!([28]),
    ] {
        doc["openings"][0]["left_copies"] = bad;
        let b = serde_json::from_value::<Batch>(doc.clone()).unwrap();
        assert!(b.validate(Model::Calibrated).is_err());
    }
}

#[test]
fn observed_ring_sequence_cannot_be_a_prospective_input() {
    let mut doc = sample();
    let opening = &mut doc["openings"][0];
    opening["left"] = json!([[27, 1, 2]]);
    opening["gear"] = json!([]);
    opening["left_history"] = json!({"units":[{"cell":2,"colors":["gold","green"]}]});
    let validate = |doc: &Value| {
        serde_json::from_value::<Batch>(doc.clone())
            .unwrap()
            .validate(Model::Calibrated)
    };
    assert!(validate(&doc).is_err());
    doc["openings"][0]["split"] = json!("retrospective");
    assert!(validate(&doc).is_ok());
    doc["openings"][0]["left"][0][0] = json!(26);
    assert!(validate(&doc).is_err());
}

#[test]
fn belt_completion_uses_the_same_slot_and_health_scaling_as_deployment() {
    let mut doc = sample();
    let opening = &mut doc["openings"][0];
    opening["split"] = json!("development");
    opening["left"] = json!([[9, 2, 24], [45, 1, 23], [3, 1, 22], [18, 1, 21]]);
    opening["left_heart_bias"] = json!(9);
    opening["left_big_solo"] = json!(true);
    opening["right"] = json!([[4, 1, 24]]);
    opening["gear"] = json!([
        {"side":"left","cell":24,"item":"rageblade"},
        {"side":"left","cell":24,"item":"red_buff"}
    ]);
    // Input can be out of order. Only the component already equipped at the
    // completion tick is available. It must be consumed exactly once.
    opening["gear_events"] = json!([
        {"side":"left","cell":24,"tick":3,"item":"visage","replaces":"belt"},
        {"side":"left","cell":24,"tick":1,"item":"belt"}
    ]);
    let decode = |v: &Value| {
        serde_json::from_value::<Batch>(v.clone())
            .unwrap()
            .validate(Model::Calibrated)
    };
    let health = |v: &Value| {
        decode(v).unwrap()[0]
            .trace(Model::Calibrated, 0)
            .0
            .frames
            .iter()
            .map(|f| f[0].1)
            .collect::<Vec<_>>()
    };
    let values = health(&doc);
    for (t, name) in [(1, "belt"), (3, "visage")] {
        let mut exact = doc.clone();
        let o = &mut exact["openings"][0];
        o["gear_events"] = json!([]);
        o["gear"]
            .as_array_mut()
            .unwrap()
            .push(json!({"side":"left","cell":24,"item":name}));
        assert_eq!(values[t], health(&exact)[0]);
    }
    assert!(values[1] - values[0] > 150);
    assert_eq!(values[2], values[1]);
    for (key, value) in [
        ("tick", json!(0)),
        ("replaces", json!("rod")),
        ("replaces", json!("tear")),
        ("item", json!("gloves")),
    ] {
        let mut bad = doc.clone();
        bad["openings"][0]["gear_events"][0][key] = value;
        assert!(decode(&bad).is_err());
    }
    let mut before = doc.clone();
    before["openings"][0]["gear_events"][1]["tick"] = json!(5);
    assert!(decode(&before).is_err());
    let mut blind = doc.clone();
    blind["openings"][0]["split"] = json!("prospective");
    assert!(decode(&blind).is_err());
}
