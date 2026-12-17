use super::*;
use Augment::*;
fn preview(selected: &[Augment], team: &[usize], foes: &[usize]) -> Fight {
    ranked_preview(selected, team, foes, 1)
}
fn ranked_preview(selected: &[Augment], team: &[usize], foes: &[usize], stars: usize) -> Fight {
    let pieces = |xs: &[usize]| {
        xs.iter()
            .enumerate()
            .map(|(n, &key)| Piece(key, 1, n as i32, vec![]))
            .collect::<Vec<_>>()
    };
    let mut left = pieces(team);
    left[0].1 = stars;
    let right = pieces(foes);
    let b = Battle {
        left: &left,
        right: &right,
        perks: [&[], &[]],
        stage: 3,
        scale: 100,
        loss: 6,
    };
    Fight::new(
        &b,
        &mut Random::seed(&[4]),
        Model::Calibrated,
        StudyInputs {
            augments: [selected, &[]],
            ..Default::default()
        },
        Some(Ledger {
            damage: Some(vec![]),
            ..Default::default()
        }),
    )
}
fn use_skill(f: &mut Fight) {
    f.trigger = Trigger::Cast;
    let enemies = f.available(1);
    f.cast(0, f.split, &enemies);
    f.trigger = Trigger::Effect;
}
fn advance(f: &mut Fight, t: usize) {
    f.now = t as i32;
    let packets = std::mem::take(&mut f.pending[t]);
    f.settle(packets);
}
fn direct(f: &mut Fight, i: usize, j: usize, n: i32) {
    f.settle(vec![Hit {
        school: School::True,
        ..Hit::new(i, j, n, false)
    }]);
}
#[test]
fn axe_override_is_per_copy_and_removes_only_the_heroes_rock_badge() {
    let mut f = preview(&[AxeCrescendo], &[8, 11, 17], &[4]);
    let u = &f.units[0];
    assert_eq!(
        (u.hp, u.stats().role, u.reach(), u.cap),
        (500, Role::Marksman, 4, 50)
    );
    assert!(!f.summons.iter().any(|a| a.kind == "idol"));
    use_skill(&mut f);
    assert_eq!(f.units[0].study.as_ref().unwrap().form.axes, 3);
    f.units[0].hp = 211;
    f.units[0].crit = 0;
    f.basic(0, 3);
    assert_eq!(f.units[0].hp, 211);
    assert!(f.pending.iter().flatten().any(|h| h.basic && h.raw == 170));
    direct(&mut f, 3, 0, 10000);
    assert_eq!(f.units[0].hp, 0);
    assert!(!f.units[0].fading);
    let f = preview(&[AxeCrescendo], &[8, 11, 17, 8], &[4]);
    assert!(f.units[0].hero && !f.units[3].hero);
    assert!(f.summons.iter().any(|a| a.kind == "idol"));
}
#[test]
fn leap_dust_tracks_each_landing_and_conserves_the_total() {
    let mut f = preview(&[DancinNPrancin], &[6], &[4, 4]);
    f.units[0].cell = 30;
    f.units[1].cell = 23;
    f.units[2].cell = 21;
    f.units[0].power = 100;
    assert_eq!(f.units[0].vamp, 18);
    use_skill(&mut f);
    advance(&mut f, 3);
    let dots = f
        .pending
        .iter()
        .flatten()
        .filter(|h| h.dst == 1)
        .collect::<Vec<_>>();
    assert_eq!(
        (dots.len(), dots.iter().map(|h| h.raw).sum::<i32>()),
        (16, 215)
    );
    assert_eq!(f.hero_target(0, 1, &[1, 2]), 2);
    f.now = 67;
    assert_eq!(f.hero_target(0, 1, &[1, 2]), 1);
}
#[test]
fn rider_stops_gaining_power_and_taking_cover_at_mount_death() {
    let mut f = preview(&[TibbersICantSeeTheStage], &[15, 47], &[8]);
    let start = f.units[0].hp;
    let ap = f.units[0].power;
    f.now = 4;
    f.hero_tick();
    direct(&mut f, 2, 0, 100);
    assert_eq!((f.units[0].hp, f.units[0].power), (start, ap + 4));
    direct(&mut f, 2, 1, 100000);
    direct(&mut f, 2, 0, 100);
    f.now = 8;
    f.hero_tick();
    assert_eq!((f.units[0].hp, f.units[0].power), (start - 100, ap + 4));
}
#[test]
fn bite_recasts_only_after_a_final_kill_and_prefers_low_health() {
    let mut f = preview(&[BiteMarks], &[0], &[4, 13, 13]);
    for (u, p) in f.units.iter_mut().zip([30, 23, 22, 24]) {
        u.cell = p;
    }
    f.units[1].hp = 1;
    f.units[2].hp = 201;
    use_skill(&mut f);
    advance(&mut f, 2);
    assert_eq!(f.units[0].recovery, 4);
    assert_eq!((f.pending[4][0].dst, f.pending[4][0].raw), (2, 175));
    advance(&mut f, 4);
    assert_eq!(f.dist(0, 2), 1);
}
#[test]
fn storm_has_no_base_flat_block_or_aura_and_earns_only_lightning_kills() {
    let mut f = preview(&[HesElectric], &[4], &[13]);
    f.units[0].cell = 30;
    f.units[1].cell = 23;
    assert_eq!(f.units[0].pulse, 0);
    f.units[1].hp = 35;
    f.units[1].resist = 0;
    use_skill(&mut f);
    advance(&mut f, 2);
    assert!(f.units[1].hp > 0);
    advance(&mut f, 3);
    assert_eq!(f.units[0].study.as_ref().unwrap().form.lightning, 2);
    f.settle(vec![Hit::new(1, 0, 140, false)]);
    assert_eq!(
        f.ledger.unwrap().damage.unwrap().last().unwrap().flat_block,
        0
    );
}
#[test]
fn lifeguard_waits_for_a_living_ally_then_grants_one_shield() {
    let mut f = preview(&[LifeguardOnDuty], &[29, 8], &[13]);
    f.now = 4;
    f.hero_tick();
    assert_eq!(f.units[0].bonus, 9);
    f.units[1].hp = f.units[1].max * 6 / 10;
    f.now = 5;
    f.hero_tick();
    assert_eq!(f.units[1].shield, 0);
    f.units[1].hp -= 1;
    f.now = 6;
    f.hero_tick();
    assert_eq!((f.units[1].shield, f.units[1].expires), (200, 30));
    advance(&mut f, 7);
    assert_eq!(f.dist(0, 2), 1);
    use_skill(&mut f);
    assert_eq!(
        f.pending.iter().flatten().filter(|h| h.raw == 54).count(),
        6
    );
}
#[test]
fn punch_executes_and_respects_the_forward_ray() {
    let mut f = preview(&[PunchLine], &[9], &[13, 13, 13]);
    for (u, p) in f.units.iter_mut().zip([28, 29, 30, 22]) {
        u.cell = p;
    }
    f.units[1].armor = 0;
    f.units[1].hp = 369;
    use_skill(&mut f);
    advance(&mut f, 1);
    assert_eq!(f.units[1].hp, 0);
    assert_eq!((f.pending[2][0].dst, f.pending[2][0].raw), (2, 100));
}

fn packets(f: &Fight, target: usize) -> Vec<i64> {
    f.pending
        .iter()
        .flatten()
        .filter(|h| h.src == 0 && h.dst == target)
        .map(|h| 10000 * i64::from(h.raw) + i64::from(h.remainder))
        .collect()
}

#[test]
fn hero_packets_across_all_four_star_sheets() {
    for t in 0..4 {
        let one = |aug: Augment, k: usize| {
            let mut f = ranked_preview(&[aug], &[k], &[13, 13, 13, 13], t + 1);
            for (u, p) in f.units.iter_mut().zip([30, 23, 22, 24, 16]) {
                u.cell = p;
            }
            let u = &mut f.units[0];
            u.crit = 0;
            u.power = 100;
            u.bonus = 0;
            f
        };
        let mut f = one(BiteMarks, 0);
        f.units[1].hp = 1;
        use_skill(&mut f);
        let bite = [250, 375, 600, 960][t];
        assert_eq!(packets(&f, 1), [bite * 10000]);
        advance(&mut f, 2);
        assert_eq!(
            (2..5).flat_map(|j| packets(&f, j)).sum::<i64>(),
            bite * 7000
        );

        let mut f = one(HesElectric, 4);
        use_skill(&mut f);
        let first = f.pending.iter().flatten().next().unwrap().dst;
        assert_eq!(packets(&f, first), [[25, 35, 60, 100][t] * 10000]);
        advance(&mut f, 2);
        assert_eq!(packets(&f, first), [[90, 135, 215, 370][t] * 10000]);

        let mut f = one(DancinNPrancin, 6);
        use_skill(&mut f);
        let first = f.pending.iter().flatten().next().unwrap().dst;
        assert_eq!(packets(&f, first), [[20, 30, 45, 80][t] * 10000]);
        advance(&mut f, 3);
        let dust = packets(&f, first);
        assert_eq!(dust.len(), 16);
        assert_eq!(dust.iter().sum::<i64>(), [215, 325, 500, 850][t] * 10000);

        let mut f = one(AxeCrescendo, 8);
        use_skill(&mut f);
        for _ in 0..3 {
            f.basic(0, 1);
        }
        assert_eq!(packets(&f, 1), [[170, 255, 405, 690][t] * 10000; 3]);
        use_skill(&mut f);
        assert_eq!(f.units[0].study.as_ref().unwrap().form.axes, 4);

        let mut f = one(PunchLine, 9);
        use_skill(&mut f);
        assert_eq!(packets(&f, 1), [[355, 535, 850, 1445][t] * 10000]);
        let mut f = one(TibbersICantSeeTheStage, 15);
        use_skill(&mut f);
        assert_eq!(packets(&f, 1), [[190, 285, 475, 810][t] * 10000]);
        assert_eq!(
            (2..5).flat_map(|j| packets(&f, j)).collect::<Vec<_>>(),
            [[60, 90, 145, 230][t] * 10000; 2]
        );
        let mut f = one(LifeguardOnDuty, 29);
        use_skill(&mut f);
        assert_eq!(packets(&f, 1), [[50, 75, 130, 225][t] * 10000; 6]);
    }
}

#[test]
fn hero_bonuses_and_crit_retain_sub_point_damage_to_contact() {
    let mut f = preview(&[BiteMarks], &[0], &[10]);
    f.units[0].power = 101;
    f.units[0].study.as_mut().unwrap().spell_crit = true;
    f.units[0].crit = 100;
    use_skill(&mut f);
    assert_eq!(packets(&f, 1), [250 * 101 * 130 * 140 / 100]);
    let mut f = preview(&[AxeCrescendo], &[8], &[13]);
    f.units[0].power = 111;
    f.units[0].bonus = 15;
    f.units[0].crit = 100;
    use_skill(&mut f);
    f.basic(0, 1);
    assert_eq!(packets(&f, 1), [(155 * 115 + 15 * 111) * 140]);
    let mut f = preview(&[PunchLine], &[9], &[10]);
    f.units[0].study.as_mut().unwrap().selected = true;
    f.units[0].power = 103;
    f.units[0].bonus = 4;
    use_skill(&mut f);
    assert_eq!(packets(&f, 1), [(305 * (104 + 45) + 50 * 103) * 100]);
    let mut f = preview(&[DancinNPrancin], &[6], &[13]);
    f.units[1].cell = 29;
    f.units[0].power = 113;
    use_skill(&mut f);
    advance(&mut f, 3);
    assert_eq!(packets(&f, 1).iter().sum::<i64>(), 215 * 113 * 100);
    let mut f = preview(&[HesElectric], &[4], &[13]);
    f.units[1].cell = 29;
    f.units[0].power = 113;
    f.units[0].study.as_mut().unwrap().form.lightning = 4;
    use_skill(&mut f);
    advance(&mut f, 2);
    assert_eq!(packets(&f, 1), [90 * 113 * 100, 40000]);
}

#[test]
fn hero_travel_checks_the_correct_hex_at_launch_and_impact() {
    let mut f = preview(&[HesElectric], &[4], &[13, 13, 13]);
    for (u, p) in f.units.iter_mut().zip([28, 29, 31, 32]) {
        u.cell = p;
    }
    assert_eq!(f.hero_target(0, 1, &[1, 2, 3]), 2);
    use_skill(&mut f);
    assert_eq!(f.pending[2][0].dst, 2);
    f.units[2].cell = 33;
    advance(&mut f, 2);
    assert_eq!(f.units[0].target, Some(1));
    assert!(packets(&f, 3).is_empty());

    let mut f = preview(&[DancinNPrancin], &[6], &[13, 13]);
    for (u, p) in f.units.iter_mut().zip([28, 32, 33]) {
        u.cell = p;
    }
    use_skill(&mut f);
    advance(&mut f, 3);
    assert_eq!(f.units[0].cell, 31);
    assert_eq!(packets(&f, 1).len(), 16);
    assert!(packets(&f, 2).is_empty());
    let mut f = preview(&[DancinNPrancin], &[6, 13], &[13]);
    for (u, p) in f.units.iter_mut().zip([28, 31, 32]) {
        u.cell = p;
    }
    // The only legal adjacent landing at distance three is occupied.
    use_skill(&mut f);
    advance(&mut f, 3);
    assert_eq!(f.units[0].cell, 28);
    assert!(packets(&f, 2).is_empty());

    let mut f = preview(&[BiteMarks], &[0], &[13, 13, 13]);
    for (u, p) in f.units.iter_mut().zip([28, 29, 32, 33]) {
        u.cell = p;
    }
    f.units[1].hp = 1;
    f.units[3].hp = 1;
    use_skill(&mut f);
    advance(&mut f, 2);
    assert_eq!(f.pending[4][0].dst, 2);
}

#[test]
fn mixed_skills_separate_ad_and_ap_and_rescue_has_a_fixed_radius() {
    for t in 0..4 {
        for (tag, key, ad, ap) in [
            (AxeCrescendo, 8, [155, 235, 375, 640], [15, 20, 30, 50]),
            (PunchLine, 9, [305, 460, 735, 1250], [50, 75, 115, 195]),
        ] {
            for power in [0, 137] {
                let mut f = ranked_preview(&[tag], &[key], &[13], t + 1);
                f.units[0].power = power;
                f.units[0].bonus = 0;
                f.units[0].crit = 0;
                use_skill(&mut f);
                if key == 8 {
                    f.basic(0, 1);
                }
                assert_eq!(
                    packets(&f, 1),
                    [ad[t] * 10000 + ap[t] * i64::from(power) * 100]
                );
            }
        }
        let mut f = ranked_preview(&[LifeguardOnDuty], &[29, 8], &[13, 13, 13], t + 1);
        for (u, p) in f.units.iter_mut().zip([28, 22, 29, 31, 32]) {
            u.cell = p;
            u.armor = 0;
        }
        f.units[0].power = 100;
        f.units[0].bonus = 0;
        f.units[1].hp = 1;
        f.now = 1;
        f.hero_tick();
        assert_eq!(
            (f.units[1].shield, f.units[1].expires),
            ([200, 300, 600, 900][t], 25)
        );
        assert_eq!(packets(&f, 2), [[120, 180, 270, 460][t] * 10000]);
        let before = f.units[3].hp;
        let outside = f.units[4].hp;
        advance(&mut f, 2);
        assert_eq!(f.units[0].cell, 28);
        assert!(f.units[3].hp < before);
        assert_eq!(f.units[4].hp, outside);
    }
}

#[test]
fn every_target_on_the_knockback_ray_is_hit_and_each_execution_can_chain() {
    for (t, raw) in [100, 150, 240, 410].into_iter().enumerate() {
        let mut f = ranked_preview(&[PunchLine], &[9], &[13, 13, 13, 13], t + 1);
        for (u, p) in f.units.iter_mut().zip([28, 29, 30, 31, 22]) {
            u.cell = p;
            u.armor = 0;
        }
        f.units[1].hp = 1;
        f.units[0].bonus = 0;
        use_skill(&mut f);
        advance(&mut f, 1);
        assert_eq!(packets(&f, 2), [raw * 10000]);
        assert_eq!(packets(&f, 3), [raw * 10000]);
        assert!(packets(&f, 4).is_empty());
        f.units[2].hp = 1;
        advance(&mut f, 2);
        assert_eq!(packets(&f, 3), [raw * 10000]);
    }
    for left in [139, 140] {
        let mut f = preview(&[PunchLine], &[9], &[13]);
        f.units[1].max = 1000;
        f.units[1].hp = 355 + left;
        f.units[1].armor = 0;
        use_skill(&mut f);
        advance(&mut f, 1);
        assert_eq!(f.units[1].hp, if left == 139 { 0 } else { 140 });
    }
}

#[test]
fn dragon_form_reuses_shield_base_and_uses_the_new_maximum() {
    for (t, base) in [350, 400, 1000].into_iter().enumerate() {
        for transformed in [false, true] {
            let mut f = ranked_preview(&[], &[61], &[13], t + 1);
            f.units[0].power = 100;
            if transformed {
                f.units[0].hp = 1;
                f.units[0].change_form();
            }
            let hp = f.units[0].max;
            use_skill(&mut f);
            assert_eq!(f.units[0].shield, base + hp / 10);
            assert_eq!(f.units[0].expires, 16);
        }
    }
}
#[test]
fn transformation_is_once_and_counts_only_subsequent_attacks() {
    let mut f = preview(&[], &[61], &[13, 13]);
    f.units[0].attacks = 2;
    let orig = f.units[0].max;
    direct(&mut f, 1, 0, orig * 3 / 10 - 1);
    assert_eq!(f.units[0].max, orig);
    direct(&mut f, 1, 0, 1);
    assert_eq!((f.units[0].max, f.units[0].cap), (orig + 250, 90));
    let count = |f: &Fight| {
        f.pending
            .iter()
            .flatten()
            .filter(|h| h.school == School::Magic && h.raw == 100)
            .count()
    };
    for _ in 0..2 {
        f.basic(0, 1);
    }
    assert_eq!(count(&f), 0);
    f.basic(0, 1);
    assert_eq!(count(&f), 2);
    direct(&mut f, 1, 0, 301);
    assert_eq!(f.units[0].max, orig + 250);
}
