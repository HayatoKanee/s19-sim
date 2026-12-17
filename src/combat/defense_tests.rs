//! Controlled arithmetic fixtures and regression checks against labeled opening panels.
use super::*;

fn setup(key: usize, rank: usize, left: &[Gear], right: &[Gear]) -> Fight {
    let battle = Battle {
        left: &[Piece(key, rank, 0, vec![])],
        right: &[Piece(6, 1, 6, vec![])],
        stage: 4,
        scale: 100,
        loss: 5,
        perks: [&[], &[]],
    };
    let mut f = Fight::new(
        &battle,
        &mut Random::seed(&[2]),
        Model::Calibrated,
        StudyInputs {
            gear: [&[left.to_vec()], &[right.to_vec()]],
            ..Default::default()
        },
        Some(Ledger {
            damage: Some(vec![]),
            ..Default::default()
        }),
    );
    f.units[0].amp = 100;
    f.units[0].crit = 0;
    f.units[0].power = 100;
    f.units[0].bonus = 0;
    f.units[1].hp = 50000;
    f.units[1].max = 50000;
    f.units[1].armor = 100;
    f.units[1].resist = 25;
    f
}
fn contact(f: &mut Fight, t: i32, raw: i32, magic: bool, trigger: Trigger) -> &DamageRecord {
    f.now = t;
    f.settle(vec![Hit {
        trigger,
        basic: trigger == Trigger::Attack,
        ..Hit::new(0, 1, raw, magic)
    }]);
    f.ledger
        .as_ref()
        .unwrap()
        .damage
        .as_ref()
        .unwrap()
        .last()
        .unwrap()
}

#[test]
fn physical_magic_true_shields_and_overkill_are_separate() {
    let mut f = setup(6, 1, &[], &[]);
    assert_eq!(
        contact(&mut f, 1, 1000, false, Trigger::Attack).after_defense,
        500
    );
    assert_eq!(
        contact(&mut f, 2, 1000, true, Trigger::Cast).after_defense,
        800
    );
    f.units[1].reduction = 35;
    f.units[1].shield = 180;
    f.units[1].hp = 100;
    f.units[0].amp = 200;
    f.settle(vec![Hit {
        school: School::True,
        ..Hit::new(0, 1, 350, false)
    }]);
    let log = f.ledger.unwrap().damage.unwrap();
    let r = log.last().unwrap();
    assert_eq!(
        (r.school, r.resistance, r.durability_pct),
        (School::True, 0, 0)
    );
    assert_eq!(
        (
            r.after_defense,
            r.contact.absorbed,
            r.contact.hp_lost,
            r.contact.overkill
        ),
        (350, 180, 100, 70)
    );
    assert_eq!(f.units[0].dealt, 1400);
}

#[test]
fn delayed_wings_preserve_amplification_until_after_resistance() {
    let mut f = setup(40, 1, &[], &[]);
    f.units[0].amp = 104;
    f.units[1].resist = 35;
    super::review_tests::cast(&mut f);
    assert!(f.pending[..6].iter().all(Vec::is_empty));
    f.now = 6;
    let hits = std::mem::take(&mut f.pending[6]);
    f.settle(hits);
    let d = &f.ledger.as_ref().unwrap().damage.as_ref().unwrap()[0];
    assert_eq!(
        (
            d.before_defense,
            d.before_defense_fraction_1e6,
            d.contact.displayed
        ),
        (124, 800000, 92)
    );
    assert_eq!(f.units[1].stun, 10);
}

#[test]
fn a_slam_requires_a_living_unit_at_landing() {
    let mut f = setup(21, 1, &[], &[]);
    super::review_tests::cast(&mut f);
    let hits = std::mem::take(&mut f.pending[1]);
    assert_eq!(hits.len(), 1);
    f.units[0].hp = 0;
    f.now = 1;
    f.settle(hits);
    assert_eq!(f.units[1].hp, 50000);
    assert!(f
        .ledger
        .as_ref()
        .unwrap()
        .damage
        .as_ref()
        .unwrap()
        .is_empty());
}

#[test]
fn a_sundering_arrow_uses_prior_armor_then_opens_a_window_for_allies() {
    // 3-1 playback. The first arrow is the only contact before the icon.
    let mut f = setup(16, 1, &[Gear::LastWhisper, Gear::Rageblade], &[]);
    f.units[0].bonus = 15;
    f.units[1].armor = 50;
    f.trigger = Trigger::Attack;
    for (t, crit, display) in [(1, 0, 38), (5, 100, 59), (19, 0, 38)] {
        f.now = t;
        f.units[0].crit = crit;
        f.basic(0, 1);
        let hits = std::mem::take(&mut f.pending[(t + 2) as usize]);
        f.now = t + 2;
        f.settle(hits);
        let packet = f
            .ledger
            .as_ref()
            .unwrap()
            .damage
            .as_ref()
            .unwrap()
            .last()
            .unwrap();
        assert_eq!(packet.contact.displayed, display);
        if t == 1 {
            assert_eq!(packet.packet_fraction_1e4, 5000);
            assert_eq!(
                contact(&mut f, 3, 50, false, Trigger::Effect)
                    .contact
                    .displayed,
                37
            );
        }
    }
}

#[test]
fn reductions_refresh_independently_and_duplicates_never_compound() {
    let mut f = setup(6, 1, &[Gear::LastWhisper, Gear::VoidStaff], &[]);
    f.units[1].armor = 115;
    f.units[1].resist = 115;
    // An item retaliation is neither a direct attack nor a spell.
    let first = contact(&mut f, 1, 1805, false, Trigger::Effect);
    assert_eq!((first.reduction_pct, first.after_defense), (0, 839));
    let a = contact(&mut f, 2, 1805, false, Trigger::Attack);
    assert_eq!((a.effective_resistance, a.after_defense), (115.0, 839));
    let repeat = contact(&mut f, 2, 1805, false, Trigger::Attack);
    assert_eq!(
        (repeat.effective_resistance, repeat.after_defense),
        (80.5, 1000)
    );
    let b = contact(&mut f, 3, 1805, true, Trigger::Cast);
    assert_eq!((b.effective_resistance, b.after_defense), (80.5, 1000));
    for (t, magic, expected) in [
        (14, false, 30),
        (15, false, 0),
        (22, true, 30),
        (23, true, 0),
    ] {
        assert_eq!(
            contact(&mut f, t, 1805, magic, Trigger::Effect).reduction_pct,
            expected
        );
    }
    let mut f = setup(6, 1, &[Gear::Evenshroud, Gear::IonicSpark], &[]);
    f.units[1].cell = 27;
    f.units[0].cell = 28;
    assert_eq!(
        contact(&mut f, 1, 1000, false, Trigger::Cast).reduction_pct,
        0
    );
    f.units[0].cell = 34;
    f.units[1].sunder = 10;
    f.units[1].shred = 10;
    for magic in [true, false] {
        assert_eq!(
            contact(&mut f, 2, 1000, magic, Trigger::Cast).reduction_pct,
            30
        );
        assert_eq!(
            contact(&mut f, 11, 1000, magic, Trigger::Cast).reduction_pct,
            30
        );
    }
    let base = f.units[0].armor;
    f.units[0].item_tick(60);
    assert_eq!(f.units[0].armor, base - 15);
    assert_eq!(
        contact(&mut f, 61, 1000, false, Trigger::Attack).reduction_pct,
        30
    );
}
#[test]
fn single_school_penetration_is_personal_and_applies_after_shred() {
    let mut f = setup(89, 1, &[Gear::LastWhisper], &[]);
    f.units[1].armor = 115;
    let opening = contact(&mut f, 1, 6093, false, Trigger::Cast);
    assert_eq!(
        (opening.effective_resistance, opening.penetration_pct),
        (74.75, 35)
    );
    let a = contact(&mut f, 1, 6093, false, Trigger::Cast);
    assert_eq!(
        (a.resistance, a.reduction_pct, a.penetration_pct),
        (115, 30, 35)
    );
    assert_eq!((a.effective_resistance, a.after_defense), (52.325, 4000));
    assert_eq!(
        contact(&mut f, 2, 1000, false, Trigger::Attack).effective_resistance,
        80.5
    );
    assert_eq!(
        contact(&mut f, 3, 1000, true, Trigger::Cast).effective_resistance,
        25.
    );
    let mut f = setup(39, 1, &[Gear::VoidStaff], &[]);
    assert_eq!(
        contact(&mut f, 1, 1000, true, Trigger::Cast).effective_resistance,
        10.5
    );
    assert_eq!(
        contact(&mut f, 2, 1000, true, Trigger::Attack).effective_resistance,
        17.5
    );
    assert_eq!(
        contact(&mut f, 3, 1000, false, Trigger::Cast).effective_resistance,
        100.
    );
}

#[test]
fn focus_durability_and_flat_block_affect_different_steps() {
    let mut f = setup(
        6,
        1,
        &[],
        &[Gear::Stoneplate, Gear::Steadfast, Gear::Bramble],
    );
    f.units[0].target = Some(1);
    let a = contact(&mut f, 1, 2100, false, Trigger::Attack);
    assert_eq!(
        (a.resistance, a.durability_pct, a.after_defense),
        (110, 20, 800)
    );
    assert_eq!(a.durability_sources.steadfast, 15);
    assert_eq!(a.durability_sources.bramble, 5);
    assert_eq!((a.alternative_damage, a.alternative_delta), (807, 7));
    let b = contact(&mut f, 2, 2100, false, Trigger::Cast);
    assert_eq!(
        (b.resistance, b.durability_pct, b.after_defense),
        (110, 15, 850)
    );
    f.units[0].target = None;
    f.units[1].hp = f.units[1].max / 2;
    let c = contact(&mut f, 3, 2000, false, Trigger::Cast);
    assert_eq!(
        (c.resistance, c.durability_pct, c.after_defense),
        (100, 5, 950)
    );
    f.units[1].key = 4;
    f.units[1].power = 100;
    let k = contact(&mut f, 4, 2000, false, Trigger::Cast);
    assert_eq!((k.flat_block, k.after_defense), (13, 937));
    assert_eq!(
        contact(&mut f, 5, 10, false, Trigger::Cast).after_defense,
        1
    );
}

#[test]
fn shielded_hits_and_spells_obey_the_same_dodge_cooldown() {
    let mut f = setup(6, 1, &[], &[]);
    f.units[1].key = 63;
    f.units[1].shield = 5000;
    for (t, pct) in [(1, 0), (2, 40), (8, 40), (9, 0), (16, 0), (17, 0), (18, 40)] {
        if t == 8 {
            f.units[1].cast_guard(t);
        }
        let d = contact(&mut f, t, 100, false, Trigger::Attack);
        assert_eq!(d.durability_sources.ability, pct, "tick {t}");
        assert_eq!(d.contact.hp_lost, 0);
    }
}
#[test]
fn defensive_cast_intervals_end_even_when_mana_is_still_locked() {
    for (key, rank, ticks, pct) in [
        (62, 1, 12, 15),
        (63, 1, 8, 40),
        (70, 1, 8, 15),
        (70, 2, 8, 15),
        (70, 3, 4, 50),
        (72, 2, 4, 30),
        (79, 1, 6, 40),
    ] {
        let mut f = setup(key, rank, &[], &[]);
        f.now = 3;
        f.cast(0, 1, &[1]);
        f.units[0].hp = 50000;
        f.units[0].max = 50000;
        for (t, want) in [(3, pct), (3 + ticks - 1, pct), (3 + ticks, 0)] {
            f.now = t;
            f.settle(vec![Hit::new(1, 0, 120, true)]);
            let d = f
                .ledger
                .as_ref()
                .unwrap()
                .damage
                .as_ref()
                .unwrap()
                .last()
                .unwrap();
            assert_eq!(
                d.durability_sources.ability, want,
                "key {key} rank {rank} tick {t}"
            );
        }
    }
}
#[test]
fn concealment_requires_three_other_living_allies_and_expires() {
    let battle = Battle {
        left: &[Piece(6, 1, 0, vec![])],
        right: &[
            Piece(39, 1, 6, vec![]),
            Piece(2, 1, 5, vec![]),
            Piece(4, 1, 4, vec![]),
            Piece(6, 1, 3, vec![]),
        ],
        stage: 4,
        scale: 100,
        loss: 5,
        perks: [&[], &[]],
    };
    let mut f = Fight::new(
        &battle,
        &mut Random::seed(&[9]),
        Model::Calibrated,
        StudyInputs::default(),
        Some(Ledger {
            damage: Some(vec![]),
            ..Default::default()
        }),
    );
    for (t, alive, want) in [(1, true, 50), (2, false, 0), (59, true, 50), (60, true, 0)] {
        f.units[4].hp = if alive { 100 } else { 0 };
        assert_eq!(
            contact(&mut f, t, 100, true, Trigger::Cast)
                .durability_sources
                .ability,
            want
        );
    }
}

#[test]
fn three_empowered_shots_have_separate_true_components() {
    for (rank, expected) in [(1, 15), (2, 25), (3, 200)] {
        let mut f = setup(63, rank, &[], &[]);
        f.units[1].max = 1000;
        f.units[1].hp = 1000;
        f.units[1].shield = 15000;
        f.trigger = Trigger::Cast;
        f.cast(0, 1, &[1]);
        assert_eq!(f.units[0].charges, 3);
        f.trigger = Trigger::Attack;
        for m in 0..4 {
            f.now = 4 * m;
            f.basic(0, 1);
            for t in 4 * m..4 * m + 4 {
                f.now = t;
                let shots = std::mem::take(&mut f.pending[t as usize]);
                f.settle(shots);
            }
        }
        let r = f.ledger.unwrap().damage.unwrap();
        assert_eq!(r.len(), 7);
        for pair in r[..6].as_chunks::<2>().0 {
            assert_eq!(
                (pair[0].school, pair[1].school),
                (School::Physical, School::True)
            );
            assert_eq!(pair[0].after_defense, [87, 132, 1200][rank - 1]);
            assert_eq!(pair[1].contact.absorbed, expected);
            assert_eq!(pair[1].contact.hp_lost, 0);
        }
        assert_eq!(r[6].school, School::Physical);
    }
}

#[test]
fn six_lasers_share_neither_rounding_nor_an_armor_reduction_tag() {
    let mut f = setup(89, 1, &[], &[]);
    f.trigger = Trigger::Cast;
    f.cast(0, 1, &[1]);
    for t in 1..=6 {
        f.now = t;
        let wave = std::mem::take(&mut f.pending[t as usize]);
        assert_eq!(wave.len(), 1);
        f.settle(wave);
    }
    assert_eq!(f.units[1].sunder, 0);
    let r = f.ledger.unwrap().damage.unwrap();
    assert_eq!(r.len(), 6);
    for step in r {
        assert_eq!(
            (step.packet, step.penetration_pct, step.after_defense),
            (155, 35, 93)
        );
    }
}

fn guard_scene(model: Model, keys: &[usize], items: &[Vec<Gear>]) -> Fight {
    let team: Vec<_> = keys
        .iter()
        .enumerate()
        .map(|(i, &key)| Piece(key, 2, i as i32, vec![]))
        .collect();
    let battle = Battle {
        left: &[Piece(6, 1, 1, vec![])],
        right: &team,
        stage: 4,
        scale: 100,
        loss: 5,
        perks: [&[], &[]],
    };
    Fight::new(
        &battle,
        &mut Random::seed(&[2]),
        model,
        StudyInputs {
            gear: [&[], items],
            ..Default::default()
        },
        Some(Ledger {
            damage: Some(vec![]),
            ..Default::default()
        }),
    )
}

#[test]
fn shared_guard_bonus_is_included_once_at_each_breakpoint() {
    // The two higher panels have the same unitemized unit and +8 from key 41.
    // At 4 and 6, the observed totals are 118 and 168 in both columns.
    let roster = [6, 21, 4, 41, 26, 58, 47];
    for (n, (observed, old)) in [
        (40, 40),
        (77, 77),
        (77, 77),
        (118, 103),
        (118, 103),
        (168, 153),
        (168, 153),
    ]
    .into_iter()
    .enumerate()
    {
        let keys = &roster[..=n];
        for model in [
            Model::ClientV4,
            Model::Approach,
            Model::Cadence,
            Model::Calibrated,
        ] {
            let mut f = guard_scene(model, keys, &[]);
            let expected = if model == Model::Calibrated {
                observed
            } else {
                old
            };
            assert_eq!((f.units[1].armor, f.units[1].resist), (expected, expected));
            for (tick, magic) in [(1, false), (2, true)] {
                let h = contact(&mut f, tick, 100 + expected, magic, Trigger::Cast);
                assert_eq!((h.resistance, h.after_defense), (expected, 100));
            }
        }
    }
    let f = guard_scene(Model::Calibrated, &[6, 21, 7], &[]);
    assert_eq!((f.units[2].armor, f.units[2].resist), (87, 87));
    assert_eq!((f.units[3].armor, f.units[3].resist), (40, 40));
}

#[test]
fn guard_emblems_count_unique_keys_and_convert_after_opening_equipment() {
    let a = [vec![], vec![Gear::Bodyguard, Gear::Vest]];
    let b = [vec![], vec![Gear::Vest, Gear::Bodyguard]];
    for items in [&a, &b] {
        let f = guard_scene(Model::Calibrated, &[6, 7], items);
        assert_eq!(f.units[1].aura, 37);
        let holder = &f.units[2];
        assert_eq!((holder.armor, holder.resist), (112, 92));
        assert_eq!((holder.bonus, holder.power), (22, 118));
        let legacy = guard_scene(Model::ClientV4, &[6, 7], items);
        assert_eq!(legacy.units[1].aura, 0);
    }
    for key in [6, 7] {
        let gear = [vec![Gear::Bodyguard], vec![Gear::Bodyguard]];
        let f = guard_scene(Model::Calibrated, &[key, key], &gear);
        assert_eq!((f.units[1].aura, f.units[2].aura), (0, 0));
    }
}

#[test]
fn last_guard_emblem_expires_after_the_whole_impact_batch() {
    let mut f = guard_scene(
        Model::Calibrated,
        &[6, 0, 7],
        &[vec![], vec![Gear::Bodyguard]],
    );
    let base = f.units[3].stats().armor;
    f.settle(vec![Hit::new(0, 1, 100_000, false)]);
    assert_eq!(f.units[1].hp, 0);
    assert_eq!(f.units[3].armor, base + 15);
    f.settle(vec![
        Hit::new(0, 2, 100_000, false),
        Hit::new(0, 3, 200, false),
    ]);
    assert_eq!(f.units[2].hp, 0);
    assert_eq!(f.units[3].armor, base);
    f.settle(vec![Hit::new(0, 3, 200, false)]);
    let log = f.ledger.unwrap().damage.unwrap();
    assert_eq!((log[2].resistance, log[3].resistance), (base + 15, base));
}

#[test]
fn ordinary_attacks_keep_fractional_ad_and_amplification_until_display() {
    for (ad, bonus, crit, packet, fraction, raw, portion, shown) in [
        (30, 28, 0, 38, 4000, 40, 320000, 9),
        (35, 0, 0, 35, 0, 36, 750000, 7),
        (45, 0, 100, 63, 0, 66, 150000, 23),
    ] {
        let mut f = setup(23, 1, &[], &[]);
        let a = &mut f.units[0];
        a.attack = ad;
        a.bonus = bonus;
        a.crit = crit;
        a.amp = 105;
        let v = &mut f.units[1];
        v.key = 4;
        v.power = 100;
        v.armor = 82;
        f.trigger = Trigger::Attack;
        f.basic(0, 1);
        let t = f.pending.iter().position(|v| !v.is_empty()).unwrap();
        f.now = t as i32;
        let hits = std::mem::take(&mut f.pending[t]);
        f.settle(hits);
        let d = &f.ledger.as_ref().unwrap().damage.as_ref().unwrap()[0];
        assert_eq!((d.packet, d.packet_fraction_1e4), (packet, fraction));
        assert_eq!(
            (d.before_defense, d.before_defense_fraction_1e6),
            (raw, portion)
        );
        assert_eq!(d.critical, crit != 0);
        assert_eq!(d.flat_block, 13);
        assert_eq!((d.after_defense, d.alternative_damage), (shown, shown));
        let expected =
            (i64::from(ad) * (100 + i64::from(bonus)) * if crit == 0 { 100 } else { 140 } * 105)
                / (182 * 100 * 100)
                - 13;
        assert_eq!(i64::from(shown), expected);
    }
}

#[test]
fn consecutive_shots_share_flat_block_only_in_one_cast_per_target() {
    for (tier, power, amp, armor, first, second, tail) in [
        (0, 118, 105, 82, 58, 71, 89),
        (1, 138, 104, 45, 74, 90, 113),
    ] {
        let mut f = setup(23, 1, &[], &[]);
        let u = &mut f.units[0];
        u.bonus = 28;
        u.power = power;
        u.amp = amp;
        u.encore = 25;
        let v = &mut f.units[1];
        v.key = 4;
        v.tier = tier;
        v.power = 100;
        v.armor = armor;
        f.trigger = Trigger::Cast;
        f.volley(0, 1, 0, false);
        for t in 3..=4 {
            f.now = t;
            let hits = std::mem::take(&mut f.pending[t as usize]);
            f.settle(hits);
        }
        let d = f.ledger.as_ref().unwrap().damage.as_ref().unwrap();
        assert_eq!(d[0].after_defense, first);
        assert_eq!(d[1].after_defense, second);
        assert_eq!([d[1].flat_block, d[2].flat_block], [0; 2]);
        let total: i64 = d[1..]
            .iter()
            .map(|x| {
                i64::from(x.before_defense) * 1_000_000 + i64::from(x.before_defense_fraction_1e6)
            })
            .sum();
        assert_eq!(total / (10_000 * i64::from(100 + armor)), tail);
        assert!(contact(&mut f, 4, 30, false, Trigger::Attack).flat_block > 0);
        assert!(contact(&mut f, 7, 100, false, Trigger::Cast).flat_block > 0);
        let timers = &mut f.units[1].study.as_mut().unwrap().timers;
        assert!(!timers.first_contact(0, 0, 8));
        assert!(timers.first_contact(1, 0, 8));
        assert!(timers.first_contact(0, 8, 8));
    }
}
#[test]
fn mixed_packets_keep_fractions_through_amplification_and_armor() {
    // Early review E1 L26, first bullet. AD and AP scale separately.
    let mut f = setup(23, 1, &[], &[]);
    f.units[0].bonus = 25;
    f.units[0].power = 118;
    f.units[0].amp = 104;
    f.units[0].encore = 25;
    f.units[1].armor = 40;
    super::review_tests::cast(&mut f);
    for t in 3..=4 {
        f.now = t;
        let hits = std::mem::take(&mut f.pending[t as usize]);
        f.settle(hits);
    }
    let log = f.ledger.unwrap().damage.unwrap();
    assert_eq!(log.len(), 3);
    assert_eq!((log[0].packet, log[0].packet_fraction_1e4), (121, 9400));
    assert_eq!(
        (log[0].before_defense, log[0].before_defense_fraction_1e6),
        (126, 817_600)
    );
    assert_eq!(
        (
            log[0].contact.displayed,
            log[1].contact.displayed + log[2].contact.displayed
        ),
        (90, 112)
    );
    assert_eq!((log[2].packet, log[2].packet_fraction_1e4), (30, 4850));
}

#[test]
fn missing_health_durability_depends_on_each_recipient() {
    // E4 L20. 207.3 hits two units with different armor. A separate
    // 200 magic packet follows; check the new HP before its reduction.
    for (armor, dr, expected) in [(40, 18, 120), (55, 0, 133)] {
        let mut f = setup(3, 2, &[], &[]);
        f.units[0].bonus = 13;
        f.units[0].power = 106;
        f.units[1].hp = 1060;
        f.units[1].max = 1170;
        f.units[1].armor = armor;
        f.units[1].resist = 40;
        f.units[1].reduction = dr;
        f.units[1].cell = 21;
        super::review_tests::cast(&mut f);
        f.now = 1;
        let hits = std::mem::take(&mut f.pending[1]);
        f.settle(hits);
        let d = &f.ledger.as_ref().unwrap().damage.as_ref().unwrap()[0];
        assert_eq!(
            (d.packet, d.packet_fraction_1e4, d.contact.displayed),
            (207, 3000, expected)
        );
        if dr > 0 {
            assert_eq!(d.trait_bonus_fraction_1e4, 6581);
            assert_eq!(d.alternative_damage, expected);
            let second = contact(&mut f, 2, 200, true, Trigger::Cast);
            assert_eq!(
                (
                    second.durability_pct,
                    second.trait_bonus_fraction_1e4,
                    second.contact.displayed
                ),
                (19, 3760, 115)
            );
        }
    }
}

#[test]
fn heal_waits_for_contact_and_survives_the_simultaneous_hit_order() {
    for (dead, shielded) in [(true, false), (false, false), (false, true)] {
        let mut f = setup(8, 2, &[], &[]);
        f.units[0].power = 115;
        f.units[0].hp = 1000;
        f.units[0].max = 1170;
        f.units[0].armor = 0;
        f.units[1].amp = 100;
        f.trigger = Trigger::Attack;
        f.basic(0, 1);
        assert_eq!(f.units[0].hp, 1000);
        if dead {
            f.units[1].hp = 0;
        }
        if shielded {
            f.units[1].shield = 300;
        }
        let mut hits = std::mem::take(&mut f.pending[1]);
        assert_eq!(hits.len(), 1);
        hits.push(Hit::new(1, 0, 100, false));
        f.now = 1;
        f.settle(hits);
        assert_eq!(f.units[0].hp, if dead { 900 } else { 930 });
    }
}

#[test]
fn overtime_reconciles_a_split_cast_and_two_basic_attacks() {
    // Development 2-2 at +2118 frames (60 fps): two blue numbers in
    // the same split. The physical packets are observed at +2196..2249.
    let mut f = setup(25, 1, &[], &[]);
    f.now = 119;
    f.update_overtime();
    assert_eq!(f.ot, 0);
    f.now = 120;
    f.update_overtime();
    assert_eq!((f.ot, f.units[0].sustain), (10, 90));
    f.now = 140;
    f.update_overtime();
    f.units[1].resist = 50;
    assert_eq!(
        contact(&mut f, 141, 300, true, Trigger::Cast)
            .contact
            .displayed,
        354
    );
    f.units[1].resist = 35;
    assert_eq!(
        contact(&mut f, 141, 160, true, Trigger::Cast)
            .contact
            .displayed,
        209
    );
    f.now = 144;
    f.update_overtime();
    f.units[1].armor = 50;
    assert_eq!(
        contact(&mut f, 146, 45, false, Trigger::Attack)
            .contact
            .displayed,
        58
    );
    assert_eq!(
        contact(&mut f, 147, 30, false, Trigger::Attack)
            .contact
            .displayed,
        38
    );
    let u = &mut f.units[0];
    assert_eq!(u.received(275), 82);
    u.charge = 0;
    u.tempo = 100;
    u.recharge(147, f.ot, Model::Calibrated);
    assert_eq!(u.charge, 194);
    assert!(u.susceptible(151));
    u.stun = 160;
    u.slow = 160;
    f.now = 152;
    f.update_overtime();
    let u = &f.units[0];
    assert_eq!((u.stun, u.slow, u.sustain), (0, 0, 30));
    assert!(!u.susceptible(152));
    assert_eq!(super::overtime(1000, 150, true), 4177);
    assert_eq!(super::overtime(1000, 150, false), 2500);
}
