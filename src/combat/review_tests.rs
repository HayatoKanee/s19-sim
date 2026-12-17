//! Isolated numerical fixtures for the optional calibration profile.
use super::*;
use crate::rules::RULES;
use crate::study::calibrated;

#[test]
fn member_bonuses_respect_each_individual_holder() {
    // The first selected member is the only one who gets the extra defenses.
    let base = reviewed(&[41, 9, 18], 1, 1);
    let mut f = start(&[41, 9, 18], 1, 1, selected(41), Model::Calibrated);
    assert_eq!(f.units[0].resist, base.units[0].resist + 25);
    assert_eq!(f.units[0].armor, base.units[0].armor + 25);
    assert_eq!(f.units[1].armor, base.units[1].armor);
    f.units[0].crit = 0;
    f.basic(0, 3);
    let extra = (f.units[0].armor + f.units[0].resist) / 2;
    assert_eq!(amounts(&f, 3), [extra, f.units[0].attack]);
    let mut f = start(&[73, 9, 18], 2, 1, selected(73), Model::Calibrated);
    f.units[0].crit = 0;
    f.basic(0, 3);
    assert_eq!(amounts(&f, 3), [f.units[0].attack + 5 * 14]);
    f.units[0].attacks = 100;
    f.basic(0, 3);
    assert_eq!(*amounts(&f, 3).last().unwrap(), f.units[0].attack + 15 * 14);
    let mut f = start(&[51, 9, 18], 1, 1, selected(51), Model::Calibrated);
    cast(&mut f);
    assert_eq!(
        amounts(&f, 3)
            .iter()
            .filter(|&&v| v == 35 * 107 / 100)
            .count(),
        5
    );
}
#[test]
fn active_bonuses_keep_their_damage_scaling_separate() {
    for (key, ad, ap) in [(18, 200, 30), (73, 315, 60)] {
        let mut f = reviewed(&[key], 1, 1);
        f.units[0].power = 200;
        f.units[0].bonus = 25;
        cast(&mut f);
        assert_eq!(amounts(&f, 1), [ad * 125 / 100 + ap * 2]);
    }
}

#[test]
fn chakrams_latch_once_and_the_volley_expires_independently() {
    for (star, bonus) in [(1, 30), (2, 30), (3, 500)] {
        for (pick, threshold) in [(selected(73), 40), (Selection::default(), 60)] {
            let mut f = start(&[73, 9, 18], star, 1, pick, Model::Calibrated);
            f.units[0].attacks = threshold - 2;
            let base = f.units[0].bonus;
            f.basic(0, 3);
            assert_eq!(f.units[0].reach(), 5);
            assert_eq!(f.units[0].bonus, base);
            f.basic(0, 3);
            assert!(f.units[0].reach() > 10);
            f.basic(0, 3);
            assert_eq!(f.units[0].bonus, base + bonus);
        }
    }
    let mut f = reviewed(&[73], 1, 1);
    f.now = 10;
    cast(&mut f);
    let u = &mut f.units[0];
    u.charge = 0;
    u.recharge(25, 0, Model::Calibrated);
    assert_eq!(u.charge, u.tempo + 60);
    u.charge = 0;
    u.recharge(26, 0, Model::Calibrated);
    assert_eq!(u.charge, u.tempo);
    let mut reference = start(&[73], 1, 1, Selection::default(), Model::ClientV4);
    reference.units[0].attacks = 59;
    reference.basic(0, 1);
    assert_eq!(reference.units[0].reach(), 5);
}

#[test]
fn spotlight_uses_contact_hexes_and_splits_only_real_overkill() {
    let mut f = reviewed(&[51], 1, 4);
    assert_eq!(f.units[0].power, 107);
    f.units[0].power = 100;
    for victim in &mut f.units[1..] {
        victim.resist = 0;
    }
    cast(&mut f);
    let mut hits = std::mem::take(&mut f.pending[4]);
    assert_eq!(hits.len(), 2);
    let area = hits.pop().unwrap();
    let hp = f.units[1].hp;
    f.now = 4;
    f.settle(vec![area]);
    assert_eq!(f.units[1..4].iter().map(|v| hp - v.hp).sum::<i32>(), 340);
    assert_eq!(f.units[4].hp, hp);
    assert!(f.units[3].hp < hp);
    f.units[1].hp = 100;
    f.settle(hits);
    let overflow = &f.pending[5];
    assert_eq!(overflow.len(), 2);
    assert_eq!(overflow.iter().map(|h| h.raw).sum::<i32>(), 215);
    assert!(overflow.iter().all(|h| !h.spill && matches!(h.dst, 2 | 3)));
    let mut solo = reviewed(&[51], 1, 1);
    cast(&mut solo);
    assert_eq!(amounts(&solo, 1), [315 * 107 / 100, 340 * 107 / 100]);
}

#[test]
fn third_explosion_extends_only_the_selected_units_radius() {
    for previous in [0, 1, 2, 3, 4, 5] {
        let mut f = start(&[18, 9, 41], 1, 4, selected(18), Model::Calibrated);
        f.units[0].casts = previous;
        cast(&mut f);
        assert_eq!(amounts(&f, 3), [287]);
        assert_eq!(amounts(&f, 4), [94]);
        assert_eq!(amounts(&f, 5).len(), usize::from(previous % 3 == 2));
        assert!(amounts(&f, 6).is_empty());
    }
}
#[test]
fn transformation_requires_a_living_holder_at_the_threshold() {
    let mut f = start(&[3, 9, 18], 1, 1, selected(3), Model::Calibrated);
    let u = &mut f.units[0];
    u.hp = 701;
    u.max = 1000;
    u.crit = 0;
    u.armor = 0;
    f.trigger = Trigger::Attack;
    f.basic(0, 3);
    let hit = amounts(&f, 3)[0];
    f.settle(vec![Hit::new(3, 0, 1, false)]);
    assert_eq!(f.units[0].hp, 700);
    f.basic(0, 3);
    assert_eq!(amounts(&f, 3), [hit, hit, hit * 35 / 100]);
    f.units[0].hp = 1000;
    f.basic(0, 3);
    assert_eq!(amounts(&f, 3).len(), 5);
}
#[test]
fn big_solo_adds_each_active_bonus_to_both_selections_only() {
    let team = [3, 9, 18, 41, 51, 67, 73, 0];
    let pick = Selection {
        first: Some(3),
        second: Some(9),
        big_solo: true,
        ..Default::default()
    };
    let f = start(&team, 1, 1, pick, Model::Calibrated);
    for u in &f.units[..2] {
        assert_eq!(u.bonus, 25);
        assert_eq!(u.power, 125);
    }
    assert_eq!(f.units[2].bonus, 15);
    assert_eq!(f.units[7].bonus, 7);
    let lower = start(&team[..5], 1, 1, pick, Model::Calibrated);
    for u in &lower.units[..2] {
        assert_eq!(u.power, 117);
    }
    assert_eq!(lower.units[2].power, 107);
}

#[test]
fn guest_counts_only_when_observed_and_can_be_selected_second() {
    let pick = Selection {
        first: Some(9),
        second: Some(93),
        guest: true,
        ..Default::default()
    };
    let mut f = start(&[93, 3, 9, 18, 41], 1, 1, pick, Model::Calibrated);
    let base = reviewed(&[93, 3, 9, 18, 41], 1, 1);
    assert_eq!(f.units[0].regen, base.units[0].regen + 2);
    assert_eq!(f.units[0].received(100), 105);
    assert_eq!(f.units[5].received(100), 100);
    assert!(f.units[0].selected() && f.units[2].selected());
    assert!(!f.units[1].selected());
    f.units[2].hp -= 100;
    f.now = 16;
    f.begin_tick();
    assert!(f.units[2].hp > f.units[2].max - 100);
    let natural = reviewed(&[3, 9, 18, 41, 51, 67, 73, 0], 1, 1);
    assert_eq!(natural.units[0].bonus, 15);
    assert_eq!(natural.units[7].bonus, 7);
    assert_eq!(natural.units[0].power, 115);
}
#[test]
fn amplified_high_star_damage_is_wide_before_division() {
    for model in [
        Model::ClientV4,
        Model::Cadence,
        Model::Approach,
        Model::Calibrated,
    ] {
        let mut f = start(&[93], 3, 1, Selection::default(), model);
        let u = &mut f.units[0];
        u.power = 260;
        u.crit = 100;
        u.study.get_or_insert_with(Default::default).spell_crit = true;
        cast(&mut f);
        let h = *f.pending.iter().flatten().next().unwrap();
        let v = ((9_999_999i64 * 260 / 100) * 140 / 100) as i32;
        assert_eq!(h.raw, v);
        f.units[1].resist = 0;
        f.settle(vec![h]);
        assert_eq!(f.ledger.unwrap().contacts[0].displayed, v);
        assert_eq!(f.units[1].hp, 0);
    }
}

#[test]
fn form_thresholds_split_the_heal_and_individual_impacts() {
    let mut dance = reviewed(&[80], 1, 1);
    dance.units[0].max = 2000;
    dance.units[0].hp = 1500;
    cast(&mut dance);
    assert!(!dance.units[0].cougar());
    assert_eq!(dance.units[0].hp, 1850);
    assert_eq!(amounts(&dance, 1), [360, 80, 80, 80]);
    let mut f = reviewed(&[80], 1, 1);
    f.units[0].max = 2000;
    f.units[0].hp = 1501;
    f.units[1].hp = 10000;
    f.units[1].max = 10000;
    cast(&mut f);
    assert_eq!(amounts(&f, 1), [150, 210, 270, 330]);
    assert_eq!(f.units[0].reach(), 1);
    let home = f.units[0].cell;
    let at = f.units[0].stats().delay;
    f.now = at;
    let contacts = std::mem::take(&mut f.pending[at as usize]);
    f.settle(contacts);
    assert_eq!(f.dist(0, 1), 1);
    assert_ne!(home, f.units[0].cell);
    f.units[0].resist = 0;
    f.settle(vec![Hit::new(1, 0, 501, true)]);
    assert_eq!(f.units[0].hp, 1000);
    assert!(f.units[0].cougar());
    f.settle(vec![Hit::new(1, 0, 1, true)]);
    assert!(!f.units[0].cougar());
    assert_eq!(f.units[0].reach(), 6);
    assert_eq!(f.units[0].cell, home);
    let harm = f.units[0].dealt;
    let cancelled = std::mem::take(&mut f.pending[(at + 1) as usize]);
    f.settle(cancelled);
    assert_eq!(f.units[0].dealt, harm);
}

#[test]
fn high_star_pounce_uses_the_older_base_and_does_not_double_the_budget() {
    let mut f = reviewed(&[80], 3, 1);
    cast(&mut f);
    let hits = amounts(&f, 1);
    assert_eq!(hits.len(), 99);
    assert_eq!(hits[0], 2000);
    assert_eq!(hits[1], 3500);
    assert_eq!(hits[98], 149000);
    assert_eq!(hits.iter().sum::<i32>(), 99 * (2000 + 149000) / 2);
}

#[test]
fn nail_aim_is_bounded_and_stacks_belong_to_the_caster_and_target() {
    let mut f = reviewed(&[59, 59], 1, 3);
    f.units[0].cell = 28;
    f.units[1].cell = 29;
    f.units[2].cell = 21;
    f.units[3].cell = 0;
    f.units[4].cell = 6;
    assert_eq!(f.dist(0, 3), 4);
    assert!(f.dist(0, 4) > 4);
    cast(&mut f);
    assert_eq!(f.ledger.as_ref().unwrap().casts[0].2, 3);
    assert_eq!(amounts(&f, 3), [15, 15, 15, 125]);
    assert!(amounts(&f, 4).is_empty());
    let at = f.units[0].stats().delay as usize;
    let tags = std::mem::take(&mut f.pending[at]);
    f.settle(tags);
    assert_eq!(f.units[0].marked_damage(3, 100), 145);
    assert_eq!(f.units[0].marked_damage(4, 100), 100);
    assert_eq!(f.units[1].marked_damage(3, 100), 100);
    let finish = std::mem::take(&mut f.pending[at + 1]);
    f.settle(finish);
    assert_eq!(f.dist(0, 3), 1);
    assert!(f.units.iter().skip(1).all(|u| u.cell != f.units[0].cell));
}

#[test]
fn jump_never_replaces_an_occupied_neighbor_or_its_original_ally() {
    let mut f = reviewed(&[80, 9, 3, 4], 1, 1);
    let home = f.units[0].cell;
    f.units[4].cell = 0;
    for (n, cell) in crate::grid::NEIGHBORS[0].iter().copied().enumerate() {
        f.units[n + 1].cell = cell;
    }
    f.land(0, 4);
    assert_eq!(f.units[0].cell, home);
    f.units[1].cell = home;
    f.units[0].cell = 14;
    cast(&mut f);
    f.jump_back(0);
    assert_eq!(f.units[1].cell, home);
    assert_eq!(DIST[f.units[0].cell][home], 1);
}

#[test]
fn lux_only_splits_to_another_opponent_and_refunds_each_elimination() {
    for count in [1, 2] {
        let mut f = reviewed(&[25], 1, count);
        for v in &mut f.units[1..] {
            v.resist = 0;
            v.hp = 80;
        }
        cast(&mut f);
        let hits = std::mem::take(&mut f.pending[3]);
        f.now = 3;
        f.settle(hits);
        assert_eq!(f.units[0].mana, 8 * count as i32);
        let impacts = &f.ledger.unwrap().contacts;
        assert_eq!(impacts.len(), count);
        assert_eq!(impacts[0].displayed, 300);
        if count > 1 {
            assert_eq!(impacts[1].displayed, 160);
        }
    }
}

#[test]
fn channel_packet_counts_and_mixed_scaling_keep_rounding_local() {
    let mut f = reviewed(&[30], 1, 1);
    f.units[0].power = 137;
    f.units[0].bonus = 20;
    cast(&mut f);
    let hits = amounts(&f, 1);
    assert_eq!(hits.len(), 10);
    assert_eq!(hits, [42; 10]);
    assert!(f.pending.iter().flatten().all(|h| h.remainder == 6800));
    assert!(f.pending[4..].iter().all(|v| v.is_empty()));
    let mut f = reviewed(&[31], 1, 1);
    cast(&mut f);
    assert_eq!(amounts(&f, 1), [55; 10]);
    assert_eq!(f.pending[10].len(), 1);
    let mut f = reviewed(&[31, 3, 6, 14], 1, 1);
    for unit in &mut f.units[..4] {
        unit.tier = 2;
    }
    cast(&mut f);
    assert_eq!(amounts(&f, 4).len(), 17);
    assert_eq!(amounts(&f, 4).iter().sum::<i32>(), 1160 + 45 * 6 + 100);
}

#[test]
fn health_threshold_and_healing_window_are_independent() {
    let mut f = reviewed(&[74], 1, 1);
    f.units[1].cell = 21;
    let u = &mut f.units[0];
    u.hp = 1000;
    u.max = 2999;
    u.boost_mundo();
    assert_eq!(u.max, 2999);
    u.max = 3000;
    u.boost_mundo();
    u.boost_mundo();
    assert_eq!((u.hp, u.max), (1750, 3750));
    cast(&mut f);
    assert_eq!(f.units[0].hp, 1750);
    for t in 1..=20 {
        f.now = t;
        f.periodic(0);
        assert_eq!(f.units[0].hp, 1750 + t * 40);
    }
    assert_eq!(amounts(&f, 1), [49; 5]);
    let mut f = reviewed(&[74], 3, 1);
    f.units[0].hp = 1;
    f.units[1].cell = 21;
    cast(&mut f);
    for t in 1..=14 {
        f.now = t;
        f.periodic(0);
        if t == 1 {
            assert!(f.units[0].hp < f.units[0].max);
        }
    }
    assert_eq!(f.units[0].hp, f.units[0].max);
    assert_eq!(amounts(&f, 1).len(), 3);
}

#[test]
fn alternating_buffs_expire_without_overwriting_shields() {
    let mut f = reviewed(&[24, 3], 1, 1);
    f.units[1].hp -= 300;
    f.units[1].shield = 111;
    f.units[2].cell = 22;
    let max = f.units[1].max;
    cast(&mut f);
    let speed = f.units[1].study.as_ref().unwrap().timers.attack_speed;
    assert_eq!(speed, round(f.units[1].stats().speed * 80));
    f.now = 10;
    f.periodic(1);
    assert!(f.units[1].study.as_ref().unwrap().timers.attack_speed < speed);
    f.now = 20;
    f.periodic(1);
    assert_eq!(f.units[1].study.as_ref().unwrap().timers.attack_speed, 0);
    cast(&mut f);
    assert_eq!(f.units[1].max, max + 175);
    assert_eq!(f.units[1].shield, 111);
    for t in 21..=40 {
        f.now = t;
        f.periodic(1);
    }
    assert_eq!(f.units[1].max, max);
    assert_eq!(f.units[1].hp, max - 300);
    assert_eq!(amounts(&f, 2), [20; 5]);
}

#[test]
fn counters_and_splash_do_not_share_a_damage_pool() {
    let mut f = reviewed(&[92], 3, 2);
    f.units[1].cell = 21;
    f.units[0].mana = 10;
    cast(&mut f);
    assert_eq!(amounts(&f, 1), [6600, 6100, 6100, 6100, 6100]);
    assert!(amounts(&f, 2).is_empty());
    assert_eq!(f.units[0].mana, 0);
    let mut f = reviewed(&[87, 22, 4, 9], 1, 2);
    cast(&mut f);
    assert_eq!(amounts(&f, 4), [130; 5]);
    assert_eq!(amounts(&f, 5), [35; 5]);
    assert_eq!(
        f.units[1..4]
            .iter()
            .filter(|u| u.shield == 125 && u.expires == 8)
            .count(),
        2
    );
}

#[test]
fn fourth_star_is_explicit_and_stays_out_of_legacy_traces() {
    let ad = [
        150, 120, 90, 126, 135, 195, 135, 90, 203, 135, 165, 135, 150, 30, 101,
    ];
    for (key, value) in ad.into_iter().enumerate() {
        let mut f = reviewed(&[key], 4, 1);
        f.units[1].cell = 21;
        assert_eq!(f.units[0].attack, value);
        assert!(f.units[0].four_star);
        let old = start(&[key], 4, 1, Selection::default(), Model::ClientV4);
        assert_eq!(old.units[0].attack, RULES.units[key].ad[2]);
        assert!(!old.units[0].four_star);
        match key {
            1 => {
                f.units[0].mana = 2;
                f.units[0].crit = 0;
                f.basic(0, 1);
                assert_eq!(amounts(&f, 1), [460]);
            }
            4 => assert_eq!(f.units[0].pulse, 50),
            8 => {
                f.units[0].hp = 1;
                let amount = f.units[0].max / 100;
                f.basic(0, 1);
                assert_eq!(f.units[0].hp, 1);
                f.now = 1;
                let packets = std::mem::take(&mut f.pending[1]);
                f.settle(packets);
                assert_eq!(f.units[0].hp, 1 + amount + 34);
            }
            _ => {
                let before = f.units[0].max;
                cast(&mut f);
                let total = amounts(&f, 1).iter().sum::<i32>();
                match key {
                    0 => {
                        assert_eq!(f.units[0].max, before + 470);
                        assert_eq!(total, 345);
                    }
                    2 => assert_eq!(amounts(&f, 1), [485, 1040]),
                    3 => assert_eq!(total, (410 * 107 + 75 * 100) / 100), // Own 7% team bonus.
                    5 => {
                        f.now = 4;
                        f.units[0].hp = 1;
                        f.periodic(0);
                        assert_eq!(f.units[0].hp, 1 + before / 100 + 85);
                    }
                    6 => assert_eq!(total, 460),
                    7 => assert_eq!(total, 825),
                    9 => assert_eq!(total, before * 14 / 100),
                    10 => assert_eq!(f.units[0].shield, 650),
                    11 => assert_eq!(total, 1115),
                    12 => {
                        f.units[0].crit = 0;
                        f.basic(0, 1);
                        assert!(amounts(&f, 1).contains(&68));
                    }
                    13 => assert_eq!(total, 600),
                    14 => assert_eq!(total, 2000),
                    _ => unreachable!(),
                }
            }
        }
    }
}

fn start(
    keys: &[usize],
    star: usize,
    foes: usize,
    selection: Selection<'_>,
    model: Model,
) -> Fight {
    start_feature(keys, star, foes, selection, model, None)
}
fn start_feature(
    keys: &[usize],
    star: usize,
    foes: usize,
    selection: Selection<'_>,
    model: Model,
    band: Option<Band>,
) -> Fight {
    let left: Vec<_> = keys
        .iter()
        .enumerate()
        .map(|(i, &key)| Piece(key, if i == 0 { star } else { 1 }, i as i32, vec![]))
        .collect();
    let right: Vec<_> = (0..foes).map(|i| Piece(0, 1, i as i32, vec![])).collect();
    let battle = Battle {
        left: &left,
        right: &right,
        stage: 2,
        perks: [&[], &[]],
        scale: 100,
        loss: 2,
    };
    let choices = [
        selection
            .checked_with_band(&left, &[], model, band)
            .unwrap(),
        OpeningChoices::default(),
    ];
    Fight::new(
        &battle,
        &mut Random::seed(&[15]),
        model,
        StudyInputs {
            choices,
            ..Default::default()
        },
        Some(Ledger::default()),
    )
}
pub(super) fn reviewed(keys: &[usize], star: usize, foes: usize) -> Fight {
    start(keys, star, foes, Selection::default(), Model::Calibrated)
}
#[test]
fn feature_grants_one_trait_without_consuming_a_slot_or_overwriting_pulses_elsewhere() {
    let f = |keys: &[usize], z, band| {
        start_feature(
            keys,
            z,
            1,
            Selection::default(),
            Model::Calibrated,
            Some(band),
        )
    };
    for (z, pulse) in [(1, 22), (2, 22), (3, 92)] {
        let mut s = f(&[93, 6, 7], z, Band::Kda);
        assert_eq!(s.units[0].traits().song > 0, z == 3);
        assert_eq!(s.units[0].cap, 221);
        assert!(!s.units[0].wears(Gear::KdaEmblem));
        s.now = 12;
        s.periodic(0);
        assert_eq!(s.units[0].mana, pulse);
        let mut p = f(&[93, 1, 8], z, Band::Pentakill);
        assert_eq!(p.teams[0].pentakill, 3);
        p.now = 12;
        p.periodic(0);
        assert_eq!(p.units[0].mana, if z == 3 { 100 } else { 30 });
    }
    let a = f(&[93, 0, 12], 1, Band::IonicSpark);
    assert_eq!(a.units[0].traits().gift, 3);
    let b = f(&[93, 4, 27], 1, Band::TrueDamage);
    assert_eq!(b.units[0].traits().extra_true, 18);
    let team = [Piece(93, 1, 0, vec![])];
    let emblems = [vec![Gear::TrueDamageEmblem]];
    assert_eq!(
        Band::TrueDamage.grouped(&team, &emblems, Model::Calibrated)[7],
        1
    );
}
fn selected(k: usize) -> Selection<'static> {
    Selection {
        first: Some(k),
        ..Default::default()
    }
}
pub(super) fn cast(f: &mut Fight) {
    f.trigger = Trigger::Cast;
    f.cast(0, f.split, &f.available(1));
}
pub(super) fn amounts(f: &Fight, target: usize) -> Vec<i32> {
    f.pending
        .iter()
        .flatten()
        .filter(|h| h.dst == target)
        .map(|h| h.raw)
        .collect()
}
#[test]
fn splash_budgets_and_unmodified_legacy_frames() {
    for (key, values) in [
        (13, [70, 105, 160]),
        (25, [160, 240, 360]),
        (39, [90, 135, 215]),
        (43, [144, 216, 344]),
        (46, [110, 165, 265]),
        (87, [175, 275, 20000]),
    ] {
        for (z, v) in values.into_iter().enumerate() {
            let mut f = reviewed(&[key], z + 1, 2);
            if key == 39 {
                // Both contacts must be in the forward arc.
                f.units[0].cell = 31;
                f.units[1].cell = 24;
                f.units[2].cell = 23;
            }
            cast(&mut f);
            if key == 43 {
                let parts = f
                    .pending
                    .iter()
                    .flatten()
                    .flat_map(|&h| f.allocate_at_contact(h))
                    .collect::<Vec<_>>();
                let sum = |j| {
                    parts
                        .iter()
                        .filter(|h| h.dst == j)
                        .map(|h| h.raw * 10000 + h.remainder)
                        .sum::<i32>()
                };
                assert_eq!(sum(1), RULES.units[43].power[z] * 10000);
                assert_eq!(sum(2), v * 10000);
                assert_eq!(parts.iter().filter(|h| h.dst == 2 && h.shred).count(), 4);
                let mut old = start(&[key], z + 1, 2, Selection::default(), Model::Approach);
                cast(&mut old);
                assert_eq!(amounts(&old, 2).iter().sum::<i32>(), [146, 220, 351][z]);
                continue;
            }
            if key == 25 {
                let volley = std::mem::take(&mut f.pending[3]);
                f.units[1].resist = 0;
                f.units[2].resist = 0;
                f.now = 3;
                f.settle(volley);
                let hits = &f.ledger.unwrap().contacts;
                assert_eq!(
                    (hits[0].target, hits[0].displayed),
                    (1, RULES.units[key].power[z])
                );
                assert_eq!((hits[1].target, hits[1].displayed), (2, v));
                continue;
            }
            assert_eq!(
                amounts(&f, 1).iter().sum::<i32>(),
                RULES.units[key].power[z],
                "{key}"
            );
            assert_eq!(
                amounts(&f, 2).iter().sum::<i32>(),
                v,
                "{key} star {}",
                z + 1
            );
        }
    }
}
#[test]
fn reviewed_timers_and_base_stats() {
    for z in 0..3 {
        for (key, duration) in [(50, [6, 7, 32]), (77, [4, 4, 40]), (93, [8, 8, 120])] {
            let mut f = reviewed(&[key], z + 1, 1);
            cast(&mut f);
            let direct = f
                .pending
                .iter()
                .flatten()
                .filter(|h| h.dst == 1)
                .collect::<Vec<_>>();
            if key == 77 {
                assert_eq!(direct[0].stun, 0);
                assert_eq!(direct[1].stun, duration[z]);
            } else {
                assert_eq!(direct[0].stun, duration[z]);
            }
        }
        for (key, duration) in [(87, [8, 8, 8]), (92, [12, 12, 40]), (93, [20, 20, 40])] {
            let mut f = reviewed(&[key], z + 1, 1);
            if key == 92 {
                f.units[1].cell = 21;
            }
            cast(&mut f);
            assert_eq!(f.units[0].expires, duration[z]);
            assert!(f.units[0].shield > 0);
            if key == 92 {
                let amount = [200, 300, 2600][z];
                assert_eq!(
                    amounts(&f, 1),
                    [[225, 350, 6600][z], amount, amount, amount, amount]
                );
            }
        }
        let mut f = reviewed(&[70], z + 1, 1);
        cast(&mut f);
        let wait = [8, 8, 4][z];
        assert_eq!((f.units[0].lock, f.units[0].action_lock), (wait, wait));
        assert_eq!(f.pending[wait as usize].len(), 1);
        let mut f = reviewed(&[93], z + 1, 1);
        f.now = 12;
        f.periodic(0);
        assert_eq!(f.units[0].expires, 12 + [12, 12, 40][z]);
        let f = reviewed(&[78], z + 1, 1);
        assert_eq!(f.units[0].attack, [85, 128, 191][z]);
    }
    assert_eq!(calibrated::durability(35, 0, 100), (35, 0));
    assert_eq!(calibrated::durability(35, 50, 100), (41, 5000));
    assert_eq!(calibrated::durability(35, 100, 100), (48, 0));
    assert_eq!(calibrated::durability(28, 100, 100), (35, 0));
    assert_eq!(calibrated::durability(18, 100, 100), (25, 0));
}

#[test]
fn combo_accounts_for_primary_share_and_finisher() {
    for (z, n, each, finish) in [(1, 10, 42, 235), (2, 10, 63, 350), (3, 30, 350, 1500)] {
        let mut f = reviewed(&[67], z, 4);
        cast(&mut f);
        let direct = n * 6 / 10;
        let mut wanted = vec![each; direct];
        wanted.push(finish);
        assert_eq!(amounts(&f, 1), wanted);
        assert_eq!(amounts(&f, 2), vec![each; (n - direct) / 2]);
        assert_eq!(amounts(&f, 3), vec![each; (n - direct) / 2]);
        assert!(amounts(&f, 4).is_empty());
        let mut f = reviewed(&[67], z, 1);
        cast(&mut f);
        assert_eq!(amounts(&f, 1).iter().sum::<i32>(), n as i32 * each + finish);
    }
}
#[test]
fn combo_basic_uses_the_skill_coefficient_in_both_schools() {
    for (star, base) in [(1, 580000), (2, 870000), (3, 1305000)] {
        for (power, bonus, magic, percent) in [
            (100, 0, false, 100),
            (110, 10, false, 110),
            (137, 0, true, 137),
        ] {
            let mut f = reviewed(&[67], star, 1);
            let u = &mut f.units[0];
            u.power = power;
            u.bonus = bonus;
            u.crit = 0;
            f.basic(0, 1);
            let h = f.pending.iter().flatten().find(|h| h.basic).unwrap();
            assert_eq!(h.school == School::Magic, magic);
            assert_eq!(h.raw * 10_000 + h.remainder, base * percent / 100);
        }
    }
    let mut f = reviewed(&[67], 1, 1);
    f.units[0].power = 137;
    let pct = f.units[0].crit_percent();
    f.combo(0, 1, &[1], true);
    let shots = f.pending.iter().flatten().collect::<Vec<_>>();
    assert!(shots
        .iter()
        .all(|h| h.critical && h.school == School::Magic));
    assert_eq!(
        shots
            .iter()
            .map(|h| h.raw * 10000 + h.remainder)
            .sum::<i32>(),
        (420 + 235) * 137 * pct
    );
}

#[test]
fn combo_selection_adds_strikes_and_penetrates_only_its_own_school() {
    for magic in [false, true] {
        let mut f = start(&[67, 9, 18], 1, 1, selected(67), Model::Calibrated);
        if magic {
            f.units[0].power = 150;
        }
        f.units[3].armor = 100;
        f.units[3].resist = 180;
        cast(&mut f);
        assert_eq!(amounts(&f, 3).len(), 13);
        assert!(f
            .pending
            .iter()
            .flatten()
            .all(|h| (h.school == School::Magic) == magic));
        let first = *f.pending.iter().flatten().next().unwrap();
        f.settle(vec![first]);
        let amount = if magic {
            63 * 100 / 226
        } else {
            42 * 100 / 170
        };
        assert_eq!(f.ledger.as_ref().unwrap().contacts[0].displayed, amount);
        f.settle(vec![Hit {
            trigger: Trigger::Attack,
            ..first
        }]);
        let normal = if magic {
            63 * 100 / 280
        } else {
            42 * 100 / 200
        };
        assert_eq!(f.ledger.as_ref().unwrap().contacts[1].displayed, normal);
    }
}
#[test]
fn shop_and_hex_instruments_have_separate_activation_and_recipients() {
    let stock = [1, 2, 3, 4, 5];
    for count in 0..=5 {
        let pick = Selection {
            band: &stock[..count],
            ..Default::default()
        };
        let f = start(&[43, 9], 1, 1, pick, Model::Calibrated);
        assert_eq!(f.units[0].power, 100 + count as i32 * 6);
        assert_eq!(f.units[1].power, 100 + count as i32 * 3);
        let benched = start(&[9], 1, 1, pick, Model::Calibrated);
        assert_eq!(benched.units[0].power, 100);
    }
    let team: Vec<_> = [10, 14, 16, 29, 46]
        .iter()
        .enumerate()
        .map(|(i, &k)| Piece(k, 1, i as i32, vec![]))
        .collect();
    let tiles = InstrumentCoverage::from_tiles(&team, &[7, 8]).unwrap();
    for (model, as_pct, mana) in [(Model::Cadence, 25, 5), (Model::Calibrated, 45, 9)] {
        let mut f = start(&[10, 14, 16, 29, 46], 1, 1, Selection::default(), model);
        let u = &mut f.units[1];
        let before = u.tempo;
        u.mana = 0;
        tiles.apply(model, &team, &mut f.units[..5]);
        let u = &mut f.units[1];
        assert_eq!(u.tempo, before + round(u.stats().speed * as_pct));
        u.hp -= 100;
        u.opening_effects(11);
        assert_eq!(u.mana, 0);
        u.opening_effects(12);
        assert_eq!(u.mana, mana);
        assert_eq!(u.hp, u.max - 100 + u.max * 2 / 100);
    }
}

#[test]
fn closest_contact_and_farthest_aim_are_distinct() {
    for flip in [false, true] {
        let pos = |c: usize| if flip { 55 - c } else { c };
        for blocked in [true, false] {
            let mut f = reviewed(&[14], 1, 3);
            for (u, c) in f.units.iter_mut().zip([0, 2, 5, 9]) {
                u.cell = pos(c);
            }
            cast(&mut f);
            assert_eq!(f.ledger.as_ref().unwrap().casts[0].2, 2);
            for t in 1..=6 {
                if t == 3 && !blocked {
                    f.units[1].cell = pos(8);
                }
                f.now = t;
                let hits = std::mem::take(&mut f.pending[t as usize]);
                f.settle(hits);
                let tick = if blocked { 3 } else { 6 };
                let j = if blocked { 1 } else { 2 };
                assert_eq!(f.units[j].hp < f.units[j].max, t >= tick);
                assert_eq!(f.units[3 - j].hp, f.units[3 - j].max);
            }
        }
        let mut f = reviewed(&[14], 1, 4);
        for (u, c) in f.units.iter_mut().zip([6, 17, 23, 31, 38]) {
            u.cell = pos(c);
        }
        cast(&mut f);
        assert_eq!(f.ledger.as_ref().unwrap().casts[0].2, 4);
    }
}

#[test]
fn opening_melee_meets_an_advancing_enemy_only_on_confirmed_steps() {
    let mut f = reviewed(&[9], 1, 2);
    for (u, p) in f.units.iter_mut().zip([45, 24, 22]) {
        u.cell = p;
    }
    f.units[0].target = Some(1);
    let occupied = (1 << 45) | (1 << 24) | (1 << 22);
    let mut blocked = [(38, 0), (30, 2), (30, 1)];
    f.intercept(&mut blocked, occupied);
    assert!(blocked.contains(&(38, 0)));
    assert_eq!(f.units[0].target, Some(1));
    let mut free = [(38, 0), (30, 2)];
    f.intercept(&mut free, occupied);
    assert!(free.contains(&(37, 0)));
    assert_eq!(f.units[0].target, Some(2));
}
#[test]
fn allied_interceptors_use_distinct_open_hexes_without_crossing() {
    let mut f = reviewed(&[21, 3], 1, 1);
    for (u, p) in f.units.iter_mut().zip([47, 48, 26]) {
        u.cell = p;
    }
    f.units[0].target = Some(2);
    f.units[1].target = Some(2);
    let occupied = (1 << 47) | (1 << 48) | (1 << 26);
    for test in [occupied, occupied | 1 << 39] {
        let mut moves = [(40, 1), (33, 2), (40, 0)];
        f.intercept(&mut moves, test);
        assert!(moves.contains(&(40, 1)) && moves.contains(&(33, 2)));
        assert!(moves.contains(&(if test == occupied { 39 } else { 40 }, 0)));
    }
}

#[test]
fn strafe_does_not_deal_damage_and_encore_has_its_own_arrival() {
    for (key, count, delay, raw) in [(23, 2, 3, 98), (7, 3, 2, 70), (84, 3, 2, 200)] {
        let mut f = reviewed(&[key], 1, 1);
        f.units[0].cell = 54;
        f.units[1].cell = 26;
        f.units[0].encore = 50;
        f.units[0].power = 100;
        f.units[0].bonus = 0;
        let hp = f.units[1].hp;
        cast(&mut f);
        let immediate = std::mem::take(&mut f.pending[0]);
        f.settle(immediate);
        assert_eq!(f.units[1].hp, hp);
        assert_eq!(f.units[0].cell, if key == 23 { 51 } else { 54 });
        assert_eq!(f.pending[delay].len(), 1);
        assert_eq!(f.pending[delay + 1].len(), if key == 23 { 2 } else { 1 });
        let hits: Vec<_> = f.pending.iter().flatten().collect();
        assert_eq!(hits.len(), count + 1);
        for (n, packet) in hits.iter().enumerate() {
            assert_eq!(packet.raw, if n == count { raw / 2 } else { raw });
            assert_eq!(matches!(packet.school, School::Magic), key != 23);
        }
    }
}

#[test]
fn dive_reaches_a_distant_foe_then_checks_the_impact_area() {
    let mut f = reviewed(&[36], 1, 3);
    for (u, p) in f.units.iter_mut().zip([30, 31, 33, 26]) {
        u.cell = p;
    }
    let before: Vec<_> = f.units.iter().map(|u| u.hp).collect();
    cast(&mut f);
    let packet = std::mem::take(&mut f.pending[2]);
    assert_eq!(packet.len(), 1);
    assert_eq!(packet[0].dst, 2);
    f.units[3].cell = 34;
    f.now = 2;
    f.settle(packet);
    assert_eq!(f.dist(0, 2), 1);
    assert_eq!(f.units[0].target, Some(2));
    assert_eq!(f.units[1].hp, before[1]);
    assert!(f.units[2].hp < before[2] && f.units[3].hp < before[3]);
}

#[test]
fn sweep_rotation_respects_occupied_hexes_and_the_original_ray() {
    let mut f = reviewed(&[3, 0], 1, 2);
    for (u, p) in f.units.iter_mut().zip([26, 33, 25, 24]) {
        u.cell = p;
    }
    cast(&mut f);
    assert_eq!(f.units[0].cell, 26);
    assert_eq!(amounts(&f, 3), [105 * 107 / 100 + 15]);
    let immediate = std::mem::take(&mut f.pending[0]);
    f.settle(immediate);
    assert_eq!(f.units[0].cell, 32);
    f.units[3].hp = 0;
    f.sweep(0, 2);
    assert_eq!(f.units[0].cell, 24);
}

#[test]
fn leap_temporarily_changes_targeting_and_has_a_separate_mana_lock() {
    let mut f = reviewed(&[36], 1, 1);
    f.now = 12;
    cast(&mut f);
    assert_eq!(f.units[0].action_lock, 18);
    f.units[1].target = Some(0);
    f.now = 13;
    f.study_aim(1, &[0], 0);
    assert_eq!(f.units[1].target, None);
    f.now = 15;
    f.study_aim(1, &[0], 0);
    assert_eq!(f.units[1].target, Some(0));
    f.units[0].gain(1000, 20);
    assert_eq!(f.units[0].mana, 0);
    f.units[0].gain(1000, 21);
    assert_eq!(f.units[0].mana, 10);
}

#[test]
fn observed_book_and_emblem_apply_stats_and_advance_a_single_trait_tier() {
    let mut f = reviewed(&[2, 15, 9], 1, 1);
    let hp = f.units[0].max;
    let ap: Vec<_> = f.units.iter().map(|u| u.power).collect();
    f.equip_recorded(GearEvent::new(1, 0, Gear::Morello).unwrap());
    assert_eq!(f.units[0].max, hp + 150);
    assert_eq!(f.units[0].power, ap[0] + 20);
    assert_eq!(f.units[0].study.as_ref().unwrap().burn, 40);
    f.equip_recorded(GearEvent::new(9, 0, Gear::ArcanistEmblem).unwrap());
    assert_eq!(f.units[0].power, ap[0] + 70);
    assert_eq!(f.units[1].power, ap[1] + 25);
    assert_eq!(f.units[2].power, ap[2] + 12);
    assert_eq!(f.units[3].power, ap[3]);
    f.units[0].lock = 30;
    f.units[0].mana = 0;
    f.now = 10;
    f.units[3].hp = 1;
    f.settle(vec![Hit::new(0, 3, 200, true)]);
    assert_eq!(f.units[0].mana, 10);
}
#[test]
fn calibrated_burn_does_not_regrant_on_hit_mana() {
    let mut f = reviewed(&[2], 1, 1);
    f.units[1].ignite(0, 0, 40, false);
    f.now = 4;
    f.begin_tick();
    let hits = std::mem::take(&mut f.pending[4]);
    assert_eq!(hits.len(), 1);
    assert!(hits[0].no_mana);
    let v = &f.units[1];
    let before = (v.hp, v.mana, v.frac);
    f.settle(hits);
    let v = &f.units[1];
    assert!(v.hp < before.0);
    assert_eq!((v.mana, v.frac), (before.1, before.2));
    f.settle(vec![Hit::new(0, 1, 100, false)]);
    assert!(f.units[1].mana > before.1);
}

#[test]
fn each_living_member_receives_an_envelope_after_the_flight() {
    let mut f = reviewed(&[15, 0, 12, 9], 1, 1);
    let speed = f.units.iter().map(|u| u.tempo).collect::<Vec<_>>();
    for u in &mut f.units {
        u.hp -= 100;
    }
    f.team_tick(16);
    assert!(f.units.iter().all(|u| u.hp == u.max - 100));
    f.team_tick(23);
    for (i, u) in f.units.iter().enumerate() {
        if i < 3 {
            assert_eq!(u.hp, u.max - 100 + u.max / 50);
            assert_eq!(u.tempo, speed[i] + round(u.stats().speed * 7));
        } else {
            assert_eq!(u.hp, u.max - 100);
            assert_eq!(u.tempo, speed[i]);
        }
    }
    f.units[0].hp = 0;
    f.team_tick(39);
    assert_eq!(f.units[0].hp, 0);
    assert_eq!(
        f.units[1].tempo,
        speed[1] + 2 * round(f.units[1].stats().speed * 7)
    );
}
#[test]
fn melee_waits_for_a_revival_only_if_there_is_no_other_target_in_reach() {
    let mut f = reviewed(&[9, 12], 1, 2);
    for (u, p) in f.units.iter_mut().zip([37, 49, 30, 24]) {
        u.cell = p;
    }
    f.units[2].fading = true;
    f.units[2].recovery = 10;
    f.units[0].target = Some(2);
    f.units[1].target = Some(2);
    f.now = 7;
    assert!(f.wait_on_revive(0, &[3]));
    assert!(!f.wait_on_revive(1, &[3]));
    f.units[3].cell = 31;
    assert!(!f.wait_on_revive(0, &[3]));
    f.now = 10;
    assert!(!f.wait_on_revive(0, &[]));
}
#[test]
fn orb_upgrades_preserve_attack_progress_and_each_orb_hits_separately() {
    let mut f = reviewed(&[12], 1, 1);
    f.units[0].charge = 230;
    f.units[0].crit = 0;
    f.now = 8;
    cast(&mut f);
    assert_eq!(f.units[0].charge, 230 - f.units[0].tempo);
    assert_eq!(f.units[0].action_lock, 9);
    f.now = 24;
    cast(&mut f);
    f.now = 26;
    f.basic(0, 1);
    assert_eq!(amounts(&f, 1), [50, 17, 17]);
}

#[test]
fn brief_disappearance_does_not_extend_on_additional_hits() {
    let mut f = start(&[3, 9, 18], 1, 1, selected(3), Model::Calibrated);
    f.now = 7;
    f.units[0].cell = 28;
    f.units[3].cell = 29;
    f.units[0].armor = 0;
    f.units[0].hp = 701;
    f.units[0].max = 1000;
    for (tick, visible) in [(7, true), (8, false), (9, false), (10, true)] {
        f.now = tick;
        f.settle(vec![Hit::new(3, 0, 1, false)]);
        f.aim(3, &[0], 0);
        assert_eq!(f.units[3].target, visible.then_some(0));
    }
    assert_eq!(f.units[0].hp, 697);
}

#[test]
fn web_keeps_its_original_aim_and_stuns_the_first_body_at_contact() {
    for flip in [false, true] {
        let pos = |c| if flip { 55usize - c } else { c };
        for (before, after, hit, tick) in [(2, 8, 2, 3), (8, 2, 1, 2), (2, 2, 1, 2)] {
            let mut f = reviewed(&[0], 1, 2);
            for (u, c) in f.units.iter_mut().zip([0, before, 6]) {
                u.cell = pos(c);
            }
            f.units[2].dealt = 301;
            cast(&mut f);
            assert_eq!(f.ledger.as_ref().unwrap().casts[0].2, 2);
            f.units[1].cell = pos(after);
            f.units[1].dealt = 400;
            for t in 1..=3 {
                f.now = t;
                let hits = std::mem::take(&mut f.pending[t as usize]);
                f.settle(hits);
                assert_eq!(f.units[hit].hp < f.units[hit].max, t >= tick);
                assert_eq!(f.units[hit].stun, if t >= tick { tick + 6 } else { 0 });
                let other = &f.units[3 - hit];
                assert_eq!((other.hp, other.stun), (other.max, 0));
            }
            let log = f.ledger.unwrap();
            assert_eq!(log.contacts.len(), 1);
            assert_eq!(log.contacts[0].target, hit);
        }
    }
}
