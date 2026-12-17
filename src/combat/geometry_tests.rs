use super::{
    review_tests::{amounts, cast, reviewed},
    *,
};

fn row(key: usize, n: usize) -> Fight {
    let mut f = reviewed(&[key], 1, n);
    for (i, u) in f.units.iter_mut().enumerate() {
        u.cell = 28 + i;
        u.crit = 0;
        u.resist = 0;
        u.armor = 0;
        u.power = 100;
        u.bonus = 0;
        u.hp = 8000;
        u.max = 8000;
    }
    f
}
fn settle(f: &mut Fight, t: i32) {
    f.now = t;
    let h = std::mem::take(&mut f.pending[t as usize]);
    f.settle(h);
}
#[test]
fn line_projection_obeys_direction_falloff_and_two_largest_live_health_bars() {
    let mut f = row(34, 6);
    cast(&mut f);
    let a = (1..=6).map(|j| amounts(&f, j)[0]).collect::<Vec<_>>();
    assert_eq!(a, [265, 185, 129, 90, 66, 66]);
    let mut f = row(52, 5);
    f.units[3].hp = 8300;
    f.units[4].hp = 8400;
    f.units[5].cell = 52;
    cast(&mut f);
    assert_eq!(amounts(&f, 1), [95]);
    assert_eq!(amounts(&f, 3), [320]);
    assert_eq!(amounts(&f, 4), [320]);
    assert!(amounts(&f, 5).is_empty());
    let mut f = row(53, 2);
    cast(&mut f);
    settle(&mut f, 2);
    assert_eq!(f.units[1].weaken, 18);
    assert_eq!(f.units[2].weaken, 18);
}

#[test]
fn short_ring_hits_the_neighbor_without_touching_the_far_row() {
    let mut f = row(27, 3);
    for (v, p) in f.units.iter_mut().zip([38, 32, 24, 6]) {
        v.cell = p;
    }
    cast(&mut f);
    assert_eq!(amounts(&f, 1), [240]);
    assert_eq!(amounts(&f, 2), [120]);
    assert!(amounts(&f, 3).is_empty());
    settle(&mut f, 2);
    assert_eq!(f.units[0].cell, 38);
    for color in [Color::Gold, Color::Red, Color::Blue, Color::Green] {
        let mut f = row(27, 1);
        f.units[0].hp = 7000;
        f.units[0]
            .study
            .get_or_insert_with(Default::default)
            .personal
            .colors = vec![color];
        cast(&mut f);
        match color {
            Color::Red => assert_eq!(amounts(&f, 1), [288]),
            Color::Green => assert_eq!(f.pending[2][0].lifesteal, 20),
            Color::Blue => assert_eq!(f.units[0].mana, 10),
            Color::Gold => assert_eq!(f.units[0].progress(0).unwrap().gold_earned, Some(1)),
        }
    }
}
#[test]
fn spinning_record_combines_two_scalings_and_stays_at_impact() {
    let mut f = row(37, 2);
    f.units[0].power = 200;
    f.units[0].bonus = 40;
    cast(&mut f);
    assert_eq!(amounts(&f, 1), [217]);
    settle(&mut f, 4);
    let a = f.units[1].hp;
    let b = f.units[2].hp;
    f.units[1].cell = 54;
    for t in (6..=14).step_by(2) {
        settle(&mut f, t);
    }
    assert_eq!(f.units[1].hp, a);
    assert!(f.units[2].hp < b);
    assert_eq!(16000 - a - f.units[2].hp, 217 + 3 * (175 + 30));
}

#[test]
fn channels_and_volley_packets_round_at_the_correct_boundary() {
    let mut f = row(43, 2);
    cast(&mut f);
    assert_eq!(amounts(&f, 1), [30; 9]);
    let mut pulses = vec![];
    for t in 1..=9 {
        let before = f.units[2].hp;
        settle(&mut f, t);
        if f.units[2].hp < before {
            pulses.push(t);
        }
    }
    assert_eq!(pulses, [1, 4, 6, 9]);
    assert_eq!(8000 - f.units[2].hp, 144);
    let mut f = row(42, 1);
    f.units[0].attacks = 2;
    f.units[0].power = 200;
    f.basic(0, 1);
    assert_eq!(amounts(&f, 1).iter().filter(|&&raw| raw == 47).count(), 3);
    let mut f = row(49, 3);
    f.units[0].casts = 3;
    cast(&mut f);
    assert_eq!(amounts(&f, 1), [27; 12]);
    f.pending.iter_mut().for_each(Vec::clear);
    cast(&mut f);
    assert_eq!(amounts(&f, 1)[0], 235);
    assert_eq!((1..=3).map(|i| amounts(&f, i).len()).sum::<usize>(), 15);
    let mut f = row(50, 5);
    f.units[0].hp = 4000;
    cast(&mut f);
    assert_eq!(f.units[0].hp, 4427);
    assert_eq!(amounts(&f, 4), [100]);
    assert!(amounts(&f, 5).is_empty());
}

#[test]
fn beam_retargets_bursts_and_stops_when_the_caster_dies() {
    let mut f = row(43, 3);
    f.units[0].amp = 105;
    for u in &mut f.units[1..] {
        u.resist = 87
    }
    f.units[3].cell = 4;
    cast(&mut f);
    settle(&mut f, 1);
    assert_eq!(8000 - f.units[2].hp, 23);
    f.units[1].hp = 0;
    f.units[3].cell = 31;
    for t in 2..=4 {
        settle(&mut f, t);
    }
    assert_eq!(8000 - f.units[2].hp, 2 * 23 + 3 * 19);
    assert_eq!(8000 - f.units[3].hp, 23);
    f.units[0].hp = 0;
    for t in 5..=9 {
        settle(&mut f, t);
    }
    assert_eq!(8000 - f.units[2].hp, 2 * 23 + 3 * 19);
}
#[test]
fn rapid_missiles_have_per_contact_feedback() {
    let mut f = row(56, 3);
    f.units[0].tempo *= 2;
    cast(&mut f);
    assert_eq!((1..=3).map(|k| amounts(&f, k).len()).sum::<usize>(), 18);
    let mut f = row(58, 1);
    f.units[1].resist = 50;
    cast(&mut f);
    assert_eq!(amounts(&f, 1), [50; 7]);
    for t in 0..16 {
        settle(&mut f, t);
    }
    assert_eq!(f.units[1].resist, 22);
    let mut f = row(60, 1);
    cast(&mut f);
    for t in 0..12 {
        settle(&mut f, t);
    }
    let v = &f.units[1];
    assert_eq!(v.study.as_ref().unwrap().personal.blue_notes, 30);
    assert_eq!(
        v.max - v.hp,
        3 * (0..10).map(|n| 19 * (100 + n * 5) / 100).sum::<i32>()
    );
}
#[test]
fn delayed_rain_requires_real_swings_and_only_one_primary_on_hit_per_burst() {
    let mut f = row(57, 1);
    cast(&mut f);
    assert!(amounts(&f, 1).is_empty());
    assert!(f.units[0].reach() > 100);
    for t in [4, 8, 12] {
        f.now = t;
        f.basic(0, 1);
    }
    f.now = 16;
    f.periodic(0);
    assert_eq!(f.pending[16].len(), 4);
    assert_eq!(f.units[0].reach(), 4);
    let mut f = row(54, 1);
    cast(&mut f);
    f.basic(0, 1);
    assert_eq!(amounts(&f, 1), [47; 5]);
    assert_eq!(f.pending.iter().flatten().filter(|h| h.basic).count(), 1);
    let mut f = row(55, 2);
    f.units[0].attacks = 12;
    f.basic(0, 1);
    assert!(f.units[0].reach() > 100);
    assert_eq!(amounts(&f, 2).len(), 2);
    assert_eq!(amounts(&f, 2)[0], amounts(&f, 1)[0] * 40 / 100);
}

#[test]
fn armor_is_taken_on_contact_and_only_arrives_on_return() {
    let mut f = row(64, 4);
    let base = f.units[0].armor;
    cast(&mut f);
    assert_eq!(amounts(&f, 1), [30]);
    assert_eq!(amounts(&f, 2), [30]);
    assert!(amounts(&f, 3).is_empty());
    settle(&mut f, 1);
    assert_eq!((f.units[0].armor, f.units[1].armor), (base, -5));
    settle(&mut f, 2);
    settle(&mut f, 3);
    assert_eq!(f.units[0].armor, base + 5);
    settle(&mut f, 4);
    assert_eq!(f.units[0].resist, 10);
    let mut f = row(65, 1);
    f.units[1].armor = 50;
    cast(&mut f);
    assert_eq!(amounts(&f, 1), [26; 30]);
    for t in 1..=8 {
        settle(&mut f, t);
    }
    assert_eq!(f.units[1].armor, 20);
}

#[test]
fn ceiling_transfer_and_lingering_zone_have_separate_windows() {
    let mut f = row(62, 4);
    cast(&mut f);
    for t in 0..=12 {
        settle(&mut f, t);
    }
    assert_eq!(f.units[0].max, 8150);
    assert_eq!(f.units[4].max, 8000);
    assert_eq!((f.units[1].max, f.units[1].hp), (7950, 7950));
    let mut f = row(68, 3);
    cast(&mut f);
    settle(&mut f, 1);
    assert_eq!(f.units[2].hp, 7975);
    assert_eq!(f.units[2].slow, 0);
    f.units[0].cell = 53;
    for t in [5, 9, 13, 17] {
        settle(&mut f, t);
    }
    assert_eq!((f.units[2].hp, f.units[2].slow), (7800, 33));
    assert_eq!(f.units[3].hp, 8000);
}

#[test]
fn repeated_discs_transfer_and_collapse_once() {
    let mut f = row(69, 6);
    for _ in 0..4 {
        f.disc(0, 1, 195);
    }
    f.now = 4;
    f.periodic(1);
    assert_eq!(f.units[1].resist, -4);
    f.units[1].hp = 0;
    f.on_final_death(1, 1);
    assert_eq!(f.units[2].study.as_ref().unwrap().personal.discs.len(), 4);
    f.disc(0, 2, 195);
    assert_eq!(amounts(&f, 2), [390]);
    assert_eq!((3..=6).map(|j| amounts(&f, j)[0]).sum::<i32>(), 390);
    settle(&mut f, 5);
    assert!(f.units[2].study.as_ref().unwrap().personal.discs.is_empty());
}

#[test]
fn lift_before_slam_and_bomb_after_stealth() {
    let mut f = row(66, 4);
    f.units[0].casts = 2;
    cast(&mut f);
    settle(&mut f, 1);
    assert_eq!(f.units[1].hp, 7600);
    assert_eq!(f.units[2].hp, 8000);
    settle(&mut f, 3);
    assert_eq!(f.units[1].hp, 7390);
    assert_eq!(f.units[2].hp, 7790);
    let mut f = row(72, 4);
    cast(&mut f);
    f.now = 1;
    f.study_aim(1, &[0], 0);
    assert_eq!(f.units[1].target, None);
    settle(&mut f, 1);
    let hp = f.units.iter().skip(1).map(|v| v.hp).sum::<i32>();
    settle(&mut f, 4);
    assert_eq!(hp - f.units.iter().skip(1).map(|v| v.hp).sum::<i32>(), 560);
    assert_eq!(f.units[4].hp, 8000);
}

#[test]
fn paint_persists_on_the_unit_and_the_original_tile_until_ignition() {
    let mut f = row(71, 4);
    let foes = [1, 2, 3, 4];
    f.units[4].cell = 53;
    cast(&mut f);
    assert!(f.painted(0, 1));
    assert!(!f.painted(0, 4));
    f.units[1].cell = 52;
    f.units[4].cell = 29;
    assert!(f.painted(0, 1) && f.painted(0, 4));
    f.units[0].casts = 2;
    f.now = 6;
    f.cast(0, 1, &foes);
    assert!(f.pending[8].iter().any(|h| h.raw == 260));
    f.team_tick(9);
    assert!(!f.painted(0, 1) && !f.painted(0, 4));
}

#[test]
fn scissors_split_the_pool_and_wind_keeps_its_total() {
    for n in 1..=5 {
        let mut f = row(75, n);
        cast(&mut f);
        settle(&mut f, 6);
        assert_eq!(f.units[0].mana, if n == 1 { 50 } else { 0 });
        assert_eq!(
            f.units.iter().skip(1).map(|v| v.max - v.hp).sum::<i32>(),
            870 + 90 * n as i32
        );
    }
    let mut f = row(76, 4);
    f.units[0].casts = 3;
    cast(&mut f);
    for t in 1..=LIMIT {
        settle(&mut f, t)
    }
    assert_eq!(f.units[4].hp, 6050);
    assert_eq!(f.units[3].hp, 5895);
    cast(&mut f);
    assert!(f.pending.iter().all(Vec::is_empty));
}

#[test]
fn followup_heavy_adds_true_damage_once_and_pinball_stops_at_twelve() {
    let mut f = row(77, 1);
    f.units[0].casts = 1;
    cast(&mut f);
    assert_eq!(amounts(&f, 1), [215, 290, 483]);
    for t in 1..=6 {
        settle(&mut f, t)
    }
    assert!(f.pending[7].is_empty());
    assert_eq!(f.units[0].mark, Some(1));
    cast(&mut f);
    for t in 7..=12 {
        settle(&mut f, t)
    }
    assert!(f.pending[13]
        .iter()
        .any(|h| h.school == School::True && h.raw == 1935));
    let mut f = row(78, 2);
    cast(&mut f);
    let mut hits = Vec::new();
    for t in 0..=20 {
        hits.extend(f.pending[t].iter().map(|h| (h.dst, h.raw)));
        settle(&mut f, t as i32);
    }
    assert_eq!(hits.len(), 12);
    assert_eq!(&hits[..3], &[(1, 165), (2, 115), (1, 80)]);
    assert_eq!(hits.last(), Some(&(2, 33)));
}

#[test]
fn claw_enhances_only_four_and_mace_replaces_attacks_after_landing() {
    let mut f = row(79, 5);
    let reach = f.units[0].reach();
    cast(&mut f);
    assert_eq!(amounts(&f, 4), [125]);
    assert_eq!(amounts(&f, 5), [100]);
    f.now = 5;
    f.periodic(0);
    assert_eq!(f.units[0].reach(), reach);
    f.now = 6;
    f.periodic(0);
    assert_eq!(f.units[0].reach(), reach + 1);
    f.pending[6].clear();
    f.basic(0, 1);
    assert_eq!(amounts(&f, 1), [315]);
    assert_eq!(amounts(&f, 3), [70]);
    assert!(amounts(&f, 4).is_empty());
}

#[test]
fn ball_grows_and_finisher_only_rearms_after_recovery() {
    let mut f = row(81, 2);
    f.now = 4;
    f.periodic(0);
    assert_eq!(amounts(&f, 1), [120]);
    assert!(amounts(&f, 2).is_empty());
    f.units[0].casts = 4;
    f.now = 8;
    f.periodic(0);
    assert_eq!(amounts(&f, 2), [264]);
    let mut f = row(82, 1);
    f.units[1].hp = 800;
    f.check_finisher(1, 1);
    assert!(f.pending[1].is_empty());
    f.units[1].hp = 799;
    for _ in 0..3 {
        f.check_finisher(1, 1)
    }
    assert_eq!(f.pending[1].len(), 1);
    settle(&mut f, 1);
    assert_eq!(f.units[1].hp, 0);
}

#[test]
fn mounting_stops_speakers_and_changes_every_third_swing() {
    let mut f = row(83, 2);
    let cap = f.units[0].cap;
    f.units[0].armor = 40;
    f.units[0].resist = 60;
    cast(&mut f);
    assert_eq!(f.units[0].shield, 650);
    settle(&mut f, 4);
    assert_eq!(f.units[1].hp, 7920);
    f.units[0].hp = 4000;
    f.units[0].mount(4);
    assert_eq!(f.units[0].cap, cap - 45);
    for t in 5..=10 {
        f.now = t;
        f.periodic(0);
        settle(&mut f, t);
    }
    assert_eq!(f.units[0].hp, 8000);
    assert_eq!(f.units[1].hp, 7920);
    f.pending.iter_mut().for_each(Vec::clear);
    f.units[0].attacks = 2;
    f.basic(0, 1);
    assert_eq!(amounts(&f, 2), [70]);
    f.pending.iter_mut().for_each(Vec::clear);
    cast(&mut f);
    settle(&mut f, 14);
    assert_eq!(f.units[1].hp, 7920 - 96 - 72);
    assert_eq!(f.units[2].hp, 7920 - 72);
}

#[test]
fn infection_refresh_keeps_one_clock_and_only_follows_uninfected_hosts() {
    let mut f = row(85, 3);
    f.trigger = Trigger::Attack;
    f.basic(0, 1);
    settle(&mut f, 2);
    let hp = f.units[1].hp;
    for t in 3..=62 {
        f.now = t;
        f.periodic(1);
        settle(&mut f, t);
    }
    assert_eq!(hp - f.units[1].hp, 85);
    f.units[1].infect(0, 85, 63);
    f.units[1].infect(0, 85, 65);
    f.now = 67;
    f.periodic(1);
    assert_eq!(amounts(&f, 1), [5]);
    f.units[1].hp = 0;
    f.on_final_death(1, 1);
    settle(&mut f, 68);
    assert_eq!(f.units[2].hp, 7930);
    assert!(f.units[2].study.as_ref().unwrap().personal.virus.is_some());
    assert_eq!(f.units[3].hp, 8000);
}

#[test]
fn area_falloff_uses_the_impact_hex_and_chandelier_keeps_the_three_bolts() {
    let mut f = row(85, 5);
    cast(&mut f);
    settle(&mut f, 4);
    assert_eq!(
        f.units[1..].iter().map(|u| 8000 - u.hp).collect::<Vec<_>>(),
        [460, 368, 276, 184, 0]
    );
    let mut f = row(88, 4);
    assert_eq!(f.units[0].vamp, 30);
    f.units[0].casts = 4;
    cast(&mut f);
    settle(&mut f, 1);
    assert_eq!(f.units[3].hp, 7890);
    assert_eq!(f.units[4].hp, 8000);
    settle(&mut f, 2);
    assert_eq!(
        f.units[1..].iter().map(|u| 8000 - u.hp).collect::<Vec<_>>(),
        [470, 510, 470, 320]
    );
}

#[test]
fn cards_have_only_five_enhanced_main_hits_and_two_splashes() {
    let mut f = row(86, 4);
    cast(&mut f);
    assert_eq!(f.units[0].charges, 5);
    for _ in 0..6 {
        f.basic(0, 1)
    }
    assert_eq!(amounts(&f, 1).len(), 6);
    assert_eq!(&amounts(&f, 1)[..5], &[110; 5]);
    assert_eq!(amounts(&f, 2), [30; 5]);
    assert_eq!(amounts(&f, 3), [30; 5]);
    assert!(amounts(&f, 4).is_empty());
    assert_eq!(f.units[0].extra_speed, 0);
}

#[test]
fn boss_uses_two_independent_budgets_and_one_steal_then_four_waves() {
    let mut f = row(90, 3);
    assert!(!f.units[0].susceptible(0));
    cast(&mut f);
    let packets = f.pending[2].clone();
    assert_eq!(packets.len(), 3);
    settle(&mut f, 2);
    assert_eq!(f.units[0].dealt, 1200);
    assert_eq!(f.units[2].stun, 6);
    assert_eq!((f.units[0].bonus, f.units[0].power), (15, 115));
    for t in [6, 10, 14, 18] {
        settle(&mut f, t)
    }
    assert_eq!(f.units[0].dealt, 1200 + 32 * 35);
    f.now = 20;
    cast(&mut f);
    settle(&mut f, 22);
    assert_eq!((f.units[0].bonus, f.units[0].power), (15, 115));
}

#[test]
fn passive_singer_cannot_attack_and_the_budget_only_splits_at_impact() {
    let mut f = row(93, 3);
    assert!(!f.units[0].susceptible(0));
    f.basic(0, 1);
    assert!(f.pending.iter().all(Vec::is_empty));
    f.units[0].bonus += 20;
    f.units[0].tempo += 40;
    f.now = 1;
    f.periodic(0);
    f.periodic(0);
    assert_eq!(f.units[0].power, 170);
    f.units[0].power = 100;
    f.now = 12;
    f.periodic(0);
    assert_eq!(f.units[0].mana, 30);
    assert_eq!(f.units[0].shield, 40);
    settle(&mut f, 12);
    cast(&mut f);
    f.units[3].hp = 0;
    settle(&mut f, 17);
    assert_eq!(f.units[1].hp, 8000 - 120 - 875);
    assert_eq!(f.units[1].stun, 25);
}

#[test]
fn each_primary_splits_once_at_impact_and_checks_the_next_board() {
    for (z, child) in [(1, 56), (2, 84), (3, 3300)] {
        let mut f = reviewed(&[73], z, 4);
        for (i, u) in f.units.iter_mut().enumerate() {
            u.cell = 28 + i;
            u.power = 100;
            u.bonus = 0;
            u.max = 12000;
            u.hp = 12000;
            u.crit = 0;
            u.armor = 0;
        }
        cast(&mut f);
        assert_eq!(f.pending[8].len(), 3);
        assert!(amounts(&f, 4).is_empty());
        settle(&mut f, 8);
        assert_eq!(f.pending[9].len(), 3);
        // Cell 27 lies between rays from all three primary cells.
        f.units[4].cell = 27;
        for wave in &f.pending[9] {
            assert_eq!(wave.raw, child);
            let parts = f.allocate_at_contact(*wave);
            assert_eq!(parts.len(), 2);
            assert!(parts.iter().all(|h| h.dst != wave.dst && h.dst != 4));
        }
        f.units[4].cell = 32;
        f.units[2].cell = 27;
        settle(&mut f, 9);
        assert_eq!(f.units[4].hp, 12000 - child * 3);
        assert!(f.pending[10].is_empty());
    }
    for a in 0..56 {
        for b in 0..56 {
            assert_eq!(geometry::in_fan(a, b), geometry::in_fan(55 - a, 55 - b));
        }
    }
}

#[test]
fn laser_uses_fresh_target_and_stops_if_the_source_dies() {
    let mut f = row(89, 2);
    f.units[0].target = Some(1);
    cast(&mut f);
    f.units[1].hp = 0;
    settle(&mut f, 1);
    let moved = f.units[0].cell;
    assert_ne!(moved, 28);
    assert_ne!(moved, 30);
    assert_eq!(f.units[2].hp, 7845);
    settle(&mut f, 2);
    assert_eq!(f.units[0].cell, moved);
    assert_eq!(f.units[2].hp, 7690);
    f.units[0].hp = 0;
    settle(&mut f, 3);
    assert_eq!(f.units[2].hp, 7690);
}

#[test]
fn new_focus_dash_has_no_contact_damage_and_preserves_occupation() {
    let mut f = row(75, 3);
    f.units[0].target = Some(1);
    f.units[2].cell = 33;
    f.units[3].cell = 34;
    f.units[1].hp = 0;
    f.on_final_death(1, 1);
    assert_eq!(f.units[0].cell, 28);
    assert_eq!(f.units[0].target, Some(2));
    settle(&mut f, 1);
    assert_eq!(f.dist(0, 2), 1);
    assert_ne!(f.units[0].cell, 34);
    assert_eq!(f.units[2].hp, 8000);
    assert!(f.ledger.as_ref().unwrap().contacts.is_empty());
}
