use super::*;
use Augment::*;
use Gear::*;
fn setup(
    units: &[(usize, i32)],
    gear: &[Vec<Gear>],
    tags: &[Augment],
    history: AugmentHistory,
) -> Fight {
    let left = units
        .iter()
        .map(|&(k, c)| Piece(k, 1, c, vec![]))
        .collect::<Vec<_>>();
    let right = vec![Piece(13, 1, 3, vec![]), Piece(7, 1, 16, vec![])];
    let b = Battle {
        left: &left,
        right: &right,
        stage: 2,
        scale: 100,
        loss: 6,
        perks: [&[], &[]],
    };
    let choices = OpeningChoices::default()
        .modifiers(&left, gear, Model::Calibrated, 6, None)
        .unwrap();
    history
        .check(&left, gear, tags, choices, Model::Calibrated)
        .unwrap();
    Fight::new(
        &b,
        &mut Random::seed(&[11]),
        Model::Calibrated,
        StudyInputs {
            gear: [gear, &[]],
            augments: [tags, &[]],
            choices: [choices, Default::default()],
            history: [Some(&history), None],
            ..Default::default()
        },
        Some(Ledger {
            damage: Some(vec![]),
            ..Default::default()
        }),
    )
}
#[test]
fn spotlight_ticks_pay_live_holders_and_share_spent_mana() {
    let mut f = setup(
        &[(51, 0), (58, 1), (74, 2), (13, 3)],
        &[vec![], vec![], vec![], vec![ManagerEmblem]],
        &[StakeholderManagement],
        AugmentHistory {
            extra_spots: vec![0, 1],
            ..Default::default()
        },
    );
    let c = f.teams[0].counters;
    assert_eq!((c.spotlight_triggers, c.spotlight_gold), (2, 2));
    f.units[3].cap = 100;
    f.units[3].mana = 60;
    for u in &mut f.units[..3] {
        u.mana = 0;
    }
    f.team_cast(3, &[4, 5]);
    assert_eq!([0, 1, 2].map(|i| f.units[i].mana), [12, 12, 0]);
    f.team_tick(19);
    f.units[1].hp = 0;
    f.team_tick(20);
    assert_eq!(f.teams[0].counters.spotlight_gold, 3);
    assert_eq!(f.units[0].mana, 24);
    assert_eq!(f.units[1].mana, 12);
}
#[test]
fn recruit_rolls_require_six_members_and_an_active_debuff() {
    let mut f = board(
        &[(2, 0), (26, 1), (28, 2), (30, 3), (55, 4), (62, 5)],
        &[],
        &[],
    );
    let mut successes = 0;
    f.now = 10;
    for seed in 0..2000 {
        f.key = Random::seed(&[seed]).battle_key(8);
        f.teams[0].counters.recruit_slots = 0;
        for (j, end) in [(6, 10), (7, 11)] {
            f.units[j]
                .study
                .get_or_insert_with(Default::default)
                .traits
                .captivated = end;
            f.trait_death(j);
        }
        let mask = f.teams[0].counters.recruit_slots;
        assert!(matches!(mask, 0 | 2));
        successes += mask / 2;
    }
    assert!((230..370).contains(&successes), "{successes}");
    let mut f = board(
        &[(2, 0), (26, 1), (28, 2), (30, 3), (55, 4), (55, 5)],
        &[],
        &[],
    );
    f.units[7]
        .study
        .get_or_insert_with(Default::default)
        .traits
        .captivated = 9;
    for seed in 0..150 {
        f.key = Random::seed(&[seed]).battle_key(8);
        f.trait_death(7);
    }
    assert_eq!(f.teams[0].counters.recruit_slots, 0);
}
fn board(units: &[(usize, i32)], gear: &[Vec<Gear>], tags: &[Augment]) -> Fight {
    setup(units, gear, tags, AugmentHistory::default())
}
fn direct(src: usize, dst: usize, n: i32) -> Hit {
    Hit {
        school: School::True,
        ..Hit::new(src, dst, n, false)
    }
}
#[test]
fn legacy_and_new_tags_are_disjoint_and_canonical() {
    for (a, name) in [
        (JeweledLotusIi, "jeweled_lotus_ii"),
        (TheDropIi, "the_drop_ii"),
        (FighterFlightIi, "fighter_flight_ii"),
        (AxeCrescendo, "axe_crescendo"),
        (GiantAndMighty, "giant_and_mighty"),
    ] {
        assert_eq!(serde_json::to_value(a).unwrap(), name);
        assert!(a.calibrated_only());
    }
    assert!(!GlassCannonGold.calibrated_only());
}
#[test]
fn opening_counts_favor_distinct_branches_and_no_double_grants() {
    let pieces = [(44, 0), (13, 1), (13, 20)];
    let gear = [vec![JazzEmblem], vec![], vec![ArcanistEmblem]];
    let a = board(&pieces, &gear, &[]);
    let b = board(
        &pieces,
        &gear,
        &[LegionOfThrees, DoubleTrouble, TwinGuardians],
    );
    for (k, hp, damage, armor) in [(0, 250, 0, 35), (1, 100, 30, 65), (2, 150, 30, 30)] {
        let x = &a.units[k];
        let y = &b.units[k];
        assert_eq!(
            (y.max - x.max, y.power - x.power, y.armor - x.armor),
            (hp, damage, armor)
        );
        assert_eq!(y.resist - x.resist, armor);
    }
    let a = board(&[(13, 0), (13, 9), (13, 19)], &[], &[DoubleTrouble]);
    assert_eq!(a.units[0].power, 100);
}
#[test]
fn position_and_loadout_filters_are_local_to_each_piece() {
    let f = board(
        &[(13, 3), (13, 27)],
        &[vec![], vec![Sword]],
        &[FindYourCenter, ItsMeBaby, MakeshiftArmorIi],
    );
    let a = &f.units[0];
    let b = &f.units[1];
    assert_eq!((a.max, a.amp, b.max, b.amp), (625, 115, 500, 115));
    assert_eq!(a.armor - b.armor, 50);
    assert!(b.tempo > a.tempo);
    let f = board(
        &[(13, 0), (13, 1), (13, 4), (13, 5), (13, 6)],
        &[],
        &[StrangeDuetIi, HoldTheLine],
    );
    for (i, u) in f.units.iter().take(5).enumerate() {
        assert_eq!(u.amp, if i < 2 { 108 } else { 100 });
    }
}
#[test]
fn recorded_stacks_can_be_zero_and_do_not_multiply_unrelated_units() {
    let f = setup(
        &[(13, 0), (44, 19)],
        &[],
        &[EarlyLearnings, InvestmentStrategyIi, NoScoutNoPivot],
        AugmentHistory {
            pvp_rounds: Some(0),
            interest: Some(15),
            units: vec![HolderHistory {
                cell: 0,
                fights: 10,
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    assert_eq!(
        (
            f.units[0].max,
            f.units[0].power,
            f.units[1].max,
            f.units[1].power
        ),
        (715, 116, 800, 103)
    );
}
#[test]
fn reactive_charge_fires_after_four_basics_on_a_per_holder_cooldown() {
    let mut f = board(&[(13, 3)], &[], &[Electrocharge]);
    f.now = 4;
    let h = Hit {
        basic: true,
        ..direct(1, 0, 1)
    };
    f.settle(vec![h, h, h, direct(1, 0, 1)]);
    assert!(f.pending[5].is_empty());
    f.settle(vec![h; 5]);
    assert_eq!(f.pending[5].len(), 1);
    assert_eq!((f.pending[5][0].raw, f.pending[5][0].dst), (25, 1));
    f.now = 8;
    f.settle(vec![h]);
    assert_eq!(f.pending[9].len(), 1);
}
#[test]
fn healing_and_shield_balances_survive_independent_expiry() {
    let mut f = board(&[(13, 3)], &[], &[CelestialBlessing]);
    f.units[0].heal(400, 1);
    assert_eq!(f.units[0].shield, 200);
    f.units[0].protect_for(80, 1, 2);
    f.settle(vec![direct(1, 0, 115)]);
    assert_eq!(f.units[0].shield, 165);
    f.now = 3;
    f.begin_tick();
    assert_eq!(f.units[0].shield, 165);
    f.units[0].heal(500, 4);
    assert_eq!(f.units[0].shield, 200);
}
#[test]
fn timed_effects_fire_only_at_their_due_ticks() {
    let mut f = board(&[(13, 3)], &[], &[ArcaneViktory, TheDropIi, SoulAwakening]);
    f.units[0].hp = 100;
    for t in 1..=47 {
        f.now = t;
        f.augment_tick(t);
    }
    assert_eq!(f.units[1].stun, 38);
    assert_eq!(
        (f.units[0].power, f.units[0].traits().extra_true),
        (115, 10)
    );
    assert!(f.pending[48].is_empty());
    f.now = 48;
    f.augment_tick(48);
    assert_eq!(f.units[0].hp, 180);
    assert_eq!(f.pending[48].len(), 2);
    assert_eq!(f.pending[48][0].raw, 60);
    f.now = 72;
    f.augment_tick(72);
    assert_eq!(f.units[2].stun, 78);
}
#[test]
fn corrosion_uses_deployment_while_the_dance_floor_uses_live_position() {
    let mut f = board(
        &[(13, 0), (13, 20)],
        &[],
        &[Corrosion, SubmitToThePit, BaronsLair],
    );
    let before = f.units[2].armor;
    f.units[2].cell = 0;
    f.units[0].cell = 55;
    f.units[1].cell = 28;
    for t in 1..=36 {
        f.now = t;
        f.augment_tick(t);
    }
    assert_eq!(f.units[2].armor, before - 12);
    assert_eq!((f.units[0].bonus, f.units[1].bonus), (4, 31));
}
#[test]
fn mana_accumulation_and_gear_credit_require_real_triggers() {
    let mut f = board(
        &[(0, 3), (13, 1)],
        &[vec![Deathcap], vec![]],
        &[OurHeartsAligned, DeadlierCaps, HealingOrbs],
    );
    f.augment_cast(1, 870);
    f.augment_cast(0, 649);
    assert_eq!(f.units[0].shield, 0);
    f.augment_cast(0, 50);
    assert_eq!(f.units[0].shield, 70);
    assert_eq!(f.buffs[0].mana_spent, 49);
    let power = f.units[0].power;
    f.units[0].hp = 100;
    f.settle(vec![direct(0, 2, 5000)]);
    assert_eq!(f.units[0].power, power + 1);
    assert_eq!(f.units[0].hp, 350);
}
#[test]
fn bonus_true_is_separate_from_the_mana_and_cannot_trigger_itself() {
    let mut f = board(&[(4, 3), (27, 1), (38, 2)], &[], &[]);
    f.units[3].key = 6;
    f.units[3].cap = 100;
    f.units[3].mana = 0;
    f.now = 1;
    f.settle(vec![Hit {
        trigger: Trigger::Attack,
        basic: true,
        ..Hit::new(0, 3, 250, false)
    }]);
    let mana = f.units[3].mana;
    assert!(mana > 0);
    let hit = f.pending[2][0];
    assert!(hit.no_mana);
    assert_eq!(hit.school, School::True);
    f.now = 2;
    f.settle(vec![hit]);
    assert_eq!(f.units[3].mana, mana);
    assert!(f.pending[3].is_empty());
}

#[test]
fn fame_requires_observed_cash_and_rewards_only_subsequent_casts() {
    use super::review_tests::cast;
    let mut f = setup(
        &[(20, 2), (20, 0)],
        &[],
        &[],
        AugmentHistory {
            units: vec![HolderHistory {
                cell: 2,
                fame: Some(165),
                quest_gold: Some(89),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    assert!(f.units[1].progress(1).is_none());
    cast(&mut f);
    let p = f.units[0].progress(0).unwrap();
    assert_eq!((p.fame, p.gold_earned), (Some(175), Some(0)));
    cast(&mut f);
    assert_eq!(f.units[0].progress(0).unwrap().gold_earned, Some(1));
    let left = [Piece(20, 1, 0, vec![])];
    for (fame, quest_gold) in [(Some(2), None), (None, Some(9)), (Some(176), Some(32))] {
        let h = AugmentHistory {
            units: vec![HolderHistory {
                cell: 0,
                fame,
                quest_gold,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(h
            .check(&left, &[], &[], Default::default(), Model::Calibrated)
            .is_err());
    }
}

#[test]
fn swords_count_assists_once_and_ribbons_only_count_lethal_spell_damage() {
    use super::review_tests::{amounts, cast};
    let mut f = setup(
        &[(48, 1), (7, 2)],
        &[],
        &[],
        AugmentHistory {
            units: vec![
                HolderHistory {
                    cell: 1,
                    sword_takedowns: 7,
                    ..Default::default()
                },
                HolderHistory {
                    cell: 2,
                    ribbon_kills: 4,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let ap = f.units[1].power;
    f.settle(vec![
        direct(0, 3, 3),
        direct(0, 3, 1),
        Hit {
            trigger: Trigger::Cast,
            ..direct(1, 3, 9000)
        },
    ]);
    assert_eq!(f.units[0].progress(0).unwrap().sword_takedowns, Some(8));
    assert_eq!(f.units[1].progress(1).unwrap().ribbon_kills, Some(5));
    assert_eq!(f.units[1].power, ap + 1);
    cast(&mut f);
    assert_eq!(amounts(&f, 2).len(), 11);
    f.settle(vec![Hit {
        trigger: Trigger::Attack,
        ..direct(1, 2, 9000)
    }]);
    assert_eq!(f.units[1].progress(1).unwrap().ribbon_kills, Some(5));
}

#[test]
fn marked_targets_remember_each_other_until_detonation_or_death() {
    let mut f = board(&[(44, 1)], &[], &[]);
    let initial = f.units[0].amp;
    let bolt = |i| Hit {
        trigger: Trigger::Cast,
        ..direct(0, i, 5)
    };
    f.settle(vec![bolt(1), bolt(2)]);
    assert_eq!(f.units[0].amp, initial);
    f.settle(vec![bolt(1)]);
    assert_eq!(f.units[0].amp, initial + 8);
    f.settle(vec![direct(0, 2, 9000)]);
    assert_eq!(f.units[0].amp, initial + 16);
    f.settle(vec![direct(0, 1, 9000)]);
    assert_eq!(f.units[0].amp, initial + 16);
}

#[test]
fn rage_triggers_once_for_selected_ally_and_refresh_only_extends_the_timer() {
    let mut f = board(&[(47, 0), (15, 2), (15, 1)], &[], &[]);
    let (hp, bonus) = (f.units[0].max, f.units[0].bonus);
    f.settle(vec![direct(3, 1, 9000)]);
    assert_eq!(f.units[0].max, hp);
    f.now = 6;
    f.settle(vec![direct(3, 2, 9000)]);
    assert_eq!(f.units[0].study.as_ref().unwrap().personal.rage_until, 30);
    f.now = 19;
    super::review_tests::cast(&mut f);
    let u = &f.units[0];
    assert_eq!(
        (
            u.max,
            u.bonus,
            u.study.as_ref().unwrap().personal.rage_until
        ),
        (hp + 300, bonus + 100, 43)
    );
}

#[test]
fn solo_and_dice_modify_only_the_qualified_deployment() {
    let initial = board(&[(0, 3)], &[], &[]);
    let mut f = setup(
        &[(0, 3)],
        &[],
        &[],
        AugmentHistory {
            solo_leveling: true,
            roll_health: Some(160),
            ..Default::default()
        },
    );
    let v = &f.units[0];
    let u = &initial.units[0];
    assert_eq!(v.max - u.max, 525 + 160);
    assert_eq!(v.bonus - u.bonus, 50);
    assert_eq!(v.power - u.power, 50);
    assert_eq!(v.crit - u.crit, 10);
    assert_eq!(v.vamp - u.vamp, 20);
    assert_eq!(v.amp - u.amp, 30);
    assert_eq!(v.study.as_ref().unwrap().benefits.reduction, 20);
    assert_eq!(f.units[1].max, initial.units[1].max);
    f.settle(vec![direct(0, 1, 10000), direct(0, 1, 10000)]);
    assert_eq!(f.teams[0].counters.solo_kills, 1);
    let h = AugmentHistory {
        solo_leveling: true,
        ..Default::default()
    };
    assert!(h
        .check(
            &[Piece(0, 1, 0, vec![]), Piece(1, 1, 1, vec![])],
            &[],
            &[],
            Default::default(),
            Model::Calibrated
        )
        .is_err());
}

fn dummy(source: u16, cell: i32, health: i32) -> Dummy {
    Dummy {
        source,
        cell,
        health,
        armor: 0,
        resist: 0,
        items: if source == 135 { vec![28, 38] } else { vec![] },
    }
}
#[test]
fn dummy_redirect_ends_on_death_and_keeps_control_on_original_target() {
    let mut f = setup(
        &[(0, 3)],
        &[],
        &[],
        AugmentHistory {
            dummies: vec![dummy(109, 27, 650)],
            ..Default::default()
        },
    );
    let d = f.ordinary;
    assert_eq!(f.summons[0].cell, Some(55));
    let before = f.units[0].hp;
    f.settle(vec![Hit {
        stun: 4,
        ..Hit::new(1, 0, 100, false)
    }]);
    assert_eq!(f.units[0].stun, 4);
    assert_eq!(f.units[d].hp, 610);
    assert_eq!(f.units[0].hp, before);
    let trace = f.ledger.as_ref().unwrap().damage.as_ref().unwrap();
    assert_eq!(trace[0].redirected_from, Some(0));
    assert_eq!(trace[0].contact.target, d);
    assert_eq!(trace[0].durability_pct, 60);
    f.settle(vec![direct(1, 0, 710), direct(1, 0, 15)]);
    assert_eq!(f.units[d].hp, 0);
    assert_eq!(f.units[0].hp, before - 15);
    assert_eq!(f.survivors(0), 1);
}
#[test]
fn first_three_permanent_deaths_make_inert_statues_and_only_neighbors_are_affected() {
    let team = [(2, 0), (26, 1), (28, 2), (30, 3)];
    let mut f = setup(
        &team,
        &[],
        &[ImmortalizedInTheater],
        AugmentHistory {
            statue_panel: Some(StatuePanel {
                health: 375,
                armor: 45,
                resist: 22,
            }),
            ..Default::default()
        },
    );
    assert_eq!(f.summons.len(), 3);
    assert!(f
        .summons
        .iter()
        .all(|s| s.born.is_none() && !s.estimated_panel));
    f.units[4].cell = 29;
    f.units[1].cell = 40;
    f.now = 9;
    f.settle(vec![direct(4, 0, 9999)]);
    let a = f.summons[0];
    assert_eq!((a.kind, a.cell, a.born), ("statue", Some(28), Some(9)));
    let u = &f.units[a.index];
    assert_eq!((u.max, u.armor, u.resist, u.tempo), (375, 45, 22, 0));
    f.settle(vec![direct(4, a.index, 375)]);
    assert_eq!(f.units[4].traits().captivated, 25);
    assert_eq!(f.units[5].traits().captivated, 0);
    assert_eq!(f.summons.iter().filter(|s| s.born.is_some()).count(), 1);
    for j in 1..4 {
        f.now += 1;
        f.settle(vec![direct(4, j, 50000)]);
    }
    assert_eq!(
        f.summons.iter().map(|s| s.born).collect::<Vec<_>>(),
        [Some(9), Some(10), Some(11)]
    );
    assert_eq!(f.survivors(0), 0);
    let f = board(&team, &[], &[ImmortalizedInTheater]);
    assert!(f.summons.iter().all(|s| s.estimated_panel));
}
#[test]
fn pinata_counts_each_dummy_separately_and_never_counts_overkill() {
    let mut f = setup(
        &[(0, 2)],
        &[],
        &[],
        AugmentHistory {
            dummies: vec![dummy(184, 3, 650), dummy(108, 5, 2000)],
            ..Default::default()
        },
    );
    assert_eq!(f.units[3].max, 650 + Belt.health() * 3);
    f.settle(vec![direct(1, 3, 699), direct(1, 4, 699)]);
    assert_eq!(f.teams[0].counters.pinata_gold, 0);
    f.settle(vec![direct(1, 3, 1), direct(1, 4, 9999)]);
    assert_eq!(f.teams[0].counters.pinata_gold, 3);
}
#[test]
fn tower_uses_current_max_hp_and_rack_stands_still() {
    let mut f = setup(
        &[(0, 1)],
        &[],
        &[],
        AugmentHistory {
            dummies: vec![dummy(70, 3, 1300), dummy(135, 4, 650)],
            ..Default::default()
        },
    );
    assert!(f.units[4].wears(Bramble));
    assert!(f.units[4].wears(Stoneplate));
    assert!(f.has_stoneplate);
    for _ in 0..15 {
        f.step();
    }
    for i in [3, 4] {
        assert_eq!(f.units[i].attacks, 0);
        assert_eq!(f.units[i].cell, 28 + i);
    }
    f.now = 16;
    f.summon_tick(16);
    let bolts = f.pending[16]
        .iter()
        .filter(|h| h.src == 3)
        .collect::<Vec<_>>();
    assert_eq!(bolts.len(), 2);
    assert!(bolts
        .iter()
        .all(|h| h.school == School::True && h.raw == f.units[h.dst].max / 20));
}
#[test]
fn observed_dummies_reject_collisions_and_invalid_inventory() {
    let a = dummy(135, 0, 650);
    let team = [Piece(0, 1, 0, vec![])];
    for d in [
        a,
        dummy(109, 28, 650),
        dummy(108, 1, 0),
        dummy(13, 1, 1),
        Dummy {
            items: vec![1, 2],
            ..dummy(135, 2, 650)
        },
    ] {
        let h = AugmentHistory {
            dummies: vec![d],
            ..Default::default()
        };
        assert!(h
            .check(&team, &[], &[], Default::default(), Model::Calibrated)
            .is_err());
    }
}

#[test]
fn qualified_tour_counts_only_member_packets_and_actual_healing() {
    let mut f = setup(
        &[
            (3, 1),
            (9, 2),
            (18, 3),
            (41, 4),
            (51, 5),
            (67, 6),
            (73, 7),
            (0, 8),
        ],
        &[],
        &[],
        AugmentHistory {
            tour: Some(crate::season::tours::Opening {
                heart: true,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    for u in &mut f.units {
        u.hp = 1000;
        u.max = 1000;
        u.armor = 0;
        u.resist = 0;
        u.amp = 100;
        u.sustain = 100;
    }
    f.units[0].armor = 100;
    f.settle(vec![Hit::new(8, 0, 200, false), Hit::new(8, 7, 200, false)]);
    f.units[0].heal(500, 3);
    f.units[7].heal(500, 3);
    f.settle(vec![
        Hit::new(0, 8, 91, false),
        Hit::new(1, 8, 63, true),
        Hit::new(7, 8, 200, true),
    ]);
    f.finalize_tours();
    let c = f.teams[0].counters.tour.unwrap();
    assert_eq!(
        (c.physical, c.magic, c.mitigated, c.restored),
        (91, 63, 100, 100)
    );
    assert!(f.teams[1].counters.tour.is_none());
}
#[test]
fn completed_remix_is_distinct_from_regular_a_and_b_sides() {
    let units = [(4, 0), (27, 1), (38, 2), (44, 3), (66, 4)];
    let normal = board(&units, &[], &[]);
    assert_eq!(normal.units[0].traits().extra_true, 30);
    let f = setup(
        &units,
        &[],
        &[],
        AugmentHistory {
            tour: Some(crate::season::tours::Opening {
                remix: true,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    assert_eq!(f.units[0].traits().extra_true, 99);
    assert_eq!(f.units[5].traits().extra_true, 0);
}
