use super::*;
use Gear::*;

fn armed(a: &[Gear], b: &[Gear]) -> Fight {
    let battle = Battle {
        left: &[Piece(6, 1, 0, vec![])],
        right: &[Piece(6, 1, 6, vec![])],
        perks: [&[], &[]],
        stage: 4,
        scale: 100,
        loss: 5,
    };
    Fight::new(
        &battle,
        &mut Random::seed(&[5]),
        Model::Calibrated,
        StudyInputs {
            gear: [&[a.to_vec()], &[b.to_vec()]],
            ..Default::default()
        },
        Some(Ledger {
            damage: Some(vec![]),
            ..Default::default()
        }),
    )
}
#[test]
fn the_third_attack_uses_pre_stack_power_for_the_entire_brew() {
    for model in [
        Model::ClientV4,
        Model::Cadence,
        Model::Approach,
        Model::Calibrated,
    ] {
        let battle = Battle {
            left: &[Piece(19, 3, 0, vec![])],
            right: &[Piece(0, 1, 6, vec![])],
            perks: [&[], &[]],
            stage: 2,
            scale: 100,
            loss: 2,
        };
        let mut f = Fight::new(
            &battle,
            &mut Random::seed(&[9]),
            model,
            StudyInputs {
                gear: [&[vec![Flickerblades]], &[]],
                ..Default::default()
            },
            None,
        );
        let u = &mut f.units[0];
        u.boost_end = 20;
        u.stack_flicker();
        u.stack_flicker();
        let before = u.power;
        let expected = before + u.max * 6 / 100;
        f.now = 1;
        f.basic(0, 1);
        assert_eq!(f.units[0].power, before + 2);
        let bonus = f
            .pending
            .iter()
            .flatten()
            .find(|h| h.school == School::Magic)
            .unwrap();
        assert_eq!(bonus.raw, expected);
    }
}

fn strike(f: &mut Fight, t: i32, raw: i32, magic: bool) {
    f.now = t;
    f.settle(vec![Hit {
        trigger: Trigger::Attack,
        basic: true,
        ..Hit::new(0, 1, raw, magic)
    }]);
}

#[test]
fn radiant_stats_and_reactions_have_independent_flags() {
    let f = armed(
        &[RadiantWarmog, RadiantDragonClaw, RadiantAdaptive],
        &[RadiantBlue, RadiantShojin, RadiantSteadfast],
    );
    let u = &f.units[0];
    assert_eq!(
        (u.max, u.hp, u.armor, u.resist, u.regen),
        (3280, 3280, 120, 280, 6)
    );
    assert_eq!((f.units[1].mana, f.units[1].on_hit_mana()), (60, 10));
    assert!(!u.wears(Warmog));
    assert!(RadiantWarmog.conflicts(Warmog));
    let mut f = armed(
        &[RadiantBloodthirster, RadiantNashor],
        &[RadiantVow, RadiantCrownguard],
    );
    let u = &mut f.units[0];
    u.hp = 300;
    f.react(0, true, 1);
    assert_eq!((f.units[0].shield, f.units[0].vamp), (500, 70));
    f.react(0, true, 1);
    assert_eq!((f.units[0].shield, f.units[0].vamp), (500, 70));
    assert!(f.units[0].wears(RadiantNashor));
    f.units[0].crit = 100;
    f.basic(0, 1);
    assert_eq!(f.units[0].mana, 51);
    let v = &mut f.units[1];
    assert_eq!((v.shield, v.mana), (405, 80));
    v.hp = 360;
    v.mana = 0;
    v.emergency(1, 2, false);
    v.emergency(1, 2, false);
    assert_eq!((v.shield, v.mana), (1080, 30));
}

#[test]
fn radiant_burn_expires_without_overwriting_a_longer_wound() {
    let mut f = armed(&[RadiantRedBuff], &[]);
    strike(&mut f, 1, 40, true);
    let v = &mut f.units[1];
    assert_eq!((v.burn, v.burn_next), (21, 5));
    v.ignite(7, 4, 40, false);
    assert_eq!(v.burn_packet(21), (0, 14));
    assert_eq!(v.burn_packet(25), (7, 7));
    assert_eq!((v.burn, v.burn_next), (44, 5));
    let mut f = armed(&[RadiantSunfire], &[]);
    f.now = 8;
    f.sunfire(0);
    assert_eq!(f.units[1].burn_packet(12), (0, 14));
}

#[test]
fn radiant_shred_reactions_and_scaling_follow_their_own_windows() {
    let mut f = armed(
        &[RadiantLastWhisper, RadiantVoidStaff, RadiantGiantSlayer],
        &[RadiantBramble, RadiantSteadfast],
    );
    strike(&mut f, 1, 100, false);
    let d = &f.ledger.as_ref().unwrap().damage.as_ref().unwrap()[0];
    assert_eq!(
        (
            d.before_defense,
            d.reduction_pct,
            d.durability_sources.bramble,
            d.durability_sources.steadfast
        ),
        (160, 0, 10, 30)
    );
    assert_eq!(f.pending[2][0].raw, 200);
    f.units[0] = armed(&[LastWhisper, VoidStaff], &[]).units.remove(0);
    strike(&mut f, 3, 50, true);
    assert!(f.units[1].sunder > 180 && f.units[1].shred > 180);
    let mut f = armed(&[RadiantIonicSpark], &[RadiantEvenshroud]);
    f.spark(1);
    assert_eq!(f.pending[0][0].raw, 120);
    f.units[0].cell = 0;
    f.units[1].cell = 3;
    assert!(f.resistance_aura(0, false));
    assert!(!f.resistance_aura(1, true));
    f.units[1].item_tick(80);
    assert_eq!(f.units[1].armor, 40);
}

#[test]
fn kraken_half_points_stop_at_fifteen_and_do_not_feed_back_into_deathblade() {
    let mut f = armed(&[Kraken, Deathblade], &[Kraken]);
    let u = &mut f.units[0];
    assert_eq!(u.bonus, 80); // 10 + 60 + floor(70 * 15%)
    let start = u.tempo;
    for _ in 0..20 {
        u.stack_kraken(true);
    }
    u.scale_items();
    let once = u.ad_x2();
    u.scale_items();
    assert_eq!((once, u.ad_x2()), (481, 481));
    assert_eq!(u.tempo - start, crate::unit::round(u.stats().speed * 15));
    let old = &mut f.units[1];
    let pct = old.legacy_attack_pct();
    for _ in 0..20 {
        old.stack_kraken(false);
    }
    assert_eq!(old.legacy_attack_pct(), pct + 52);
    assert_eq!(old.ad_x2(), pct * 2);
}

#[test]
fn radiant_timers_and_stack_limits_are_not_normal_item_values() {
    let mut f = armed(
        &[RadiantTitan, RadiantKraken, RadiantQuicksilver],
        &[RadiantArchangel, RadiantDeathcap, RadiantDeathblade],
    );
    let a = &mut f.units[0];
    let tempo = a.tempo;
    assert!(!a.susceptible(179));
    for _ in 0..30 {
        a.stack_titan();
        a.stack_kraken(true);
    }
    assert_eq!(
        (a.max, a.power, a.bonus, a.tempo - tempo),
        (910, 200, 225, 18)
    );
    assert_eq!(a.ad_x2(), 650);
    let b = &mut f.units[1];
    b.item_tick(20);
    b.scale_items();
    b.scale_items();
    assert_eq!((b.power, b.bonus), (379, 130));
}

#[test]
fn deferred_loss_reconciles_without_losing_credit_or_killing() {
    let mut f = armed(&[], &[DeathsDefiance]);
    f.units[1].resist = 0;
    f.units[1].shield = 10;
    strike(&mut f, 3, 111, true);
    let hit = &f.ledger.as_ref().unwrap().damage.as_ref().unwrap()[0];
    assert_eq!(
        (
            hit.contact.absorbed,
            hit.contact.hp_lost,
            hit.deferred,
            hit.contact.overkill
        ),
        (10, 51, 50, 0)
    );
    assert_eq!(f.units[1].hp, 649);
    for t in 4..=19 {
        f.now = t;
        f.artifact_tick();
    }
    assert_eq!((f.units[1].hp, f.units[0].dealt), (599, 101));
    let credited: i32 = f
        .ledger
        .as_ref()
        .unwrap()
        .damage
        .as_ref()
        .unwrap()
        .iter()
        .map(|d| d.contact.hp_lost)
        .sum();
    assert_eq!(credited, 101);
    strike(&mut f, 20, 700, true);
    for t in 21..=36 {
        f.now = t;
        f.artifact_tick();
    }
    assert_eq!(f.units[1].hp, 1);
    assert_eq!(f.units[0].dealt, 699);
}

#[test]
fn stasis_and_conversion_have_finite_nonstacking_windows() {
    let mut f = armed(&[ForbiddenIdol], &[ZhonyasParadox]);
    f.units[0].protect(100, 1);
    assert_eq!(
        (f.units[0].hp, f.units[0].max, f.units[0].shield),
        (1240, 1240, 60)
    );
    f.units[1].resist = 0;
    strike(&mut f, 2, 420, true);
    assert!(f.available(1).is_empty());
    assert!(!f.units[1].susceptible(13));
    strike(&mut f, 13, 20, true);
    assert_eq!(f.units[1].hp, 280);
    strike(&mut f, 14, 20, true);
    assert_eq!(f.units[1].hp, 260);
    assert_eq!(f.available(1), [1]);
}

#[test]
fn artifact_stacks_opening_timeouts_and_refunds() {
    let mut f = armed(
        &[Dawncore, Manazane, LightshieldCrest],
        &[MogulsMail, TalismanOfAscension, Hullcrusher],
    );
    assert_eq!((f.units[0].cap, f.units[1].max), (90, 1950));
    f.units[0].mana = 90;
    f.now = 1;
    f.cast(0, 1, &[1]);
    assert_eq!(f.units[0].cap, 86);
    for t in 2..=21 {
        f.now = t;
        f.artifact_tick();
    }
    assert_eq!(f.units[0].mana, 86);
    assert_eq!(f.units[0].shield, 133);
    for t in 22..=60 {
        strike(&mut f, t, 1, true);
    }
    assert_eq!((f.units[1].armor, f.units[1].max), (135, 2055));
    f.now = 88;
    f.artifact_tick();
    assert_eq!(f.units[1].max, 4110);
    assert_eq!(f.units[1].amp, 220);
}

#[test]
fn artifact_reactions_use_hit_school_and_credit_kills_once() {
    let mut f = armed(&[BlightingJewel, WitsEnd, GoldCollector], &[Mittens]);
    f.units[0].hp = 500;
    f.units[1].resist = 3;
    strike(&mut f, 1, 103, true);
    assert_eq!(f.units[0].hp, 525);
    assert_eq!(f.units[1].resist, 0);
    let before = f.units[0].mana;
    strike(&mut f, 2, 20, true);
    assert_eq!(f.units[0].mana, before + 2);
    f.units[1].ignite(0, 2, 12, true);
    assert!(f.units[1].burn_src.is_none());
    f.units[1].hp = 85;
    strike(&mut f, 3, 2, true);
    assert_eq!(f.units[1].hp, 0);
    let ledger = f.ledger.unwrap().damage.unwrap();
    let execute = ledger.last().unwrap();
    assert_eq!(
        (execute.school, execute.contact.hp_lost),
        (School::True, 83)
    );
}

#[test]
fn artifact_drops_have_distinct_thresholds_and_independent_streams() {
    let mut f = armed(&[Gambler, GoldCollector], &[MogulsMail]);
    f.units[1].resist = 0;
    let starting = f.units[1].max;
    for t in 1..35 {
        strike(&mut f, t, 20, true);
        f.units[1].hp = f.units[1].max;
    }
    let paid = |f: &Fight| f.units[1].progress(1).unwrap().artifact_gold.unwrap().mail;
    assert_eq!(paid(&f), 0);
    strike(&mut f, 35, 20, true);
    assert_eq!(f.units[1].max, starting + 105);
    assert_eq!(paid(&f), 1);
    strike(&mut f, 36, 20, true);
    for t in 36..79 {
        f.now = t;
        f.artifact_tick();
        assert_eq!(paid(&f), 1);
    }
    f.now = 79;
    f.artifact_tick();
    assert_eq!(paid(&f), 2);

    f.basic(0, 1);
    assert_eq!(f.units[0].artifact().unwrap().swings, 1);
    // An actual execute, rather than a naturally lethal hit, earns a roll.
    f.units[1].hp = 50;
    strike(&mut f, 80, 10, true);
    assert_eq!(f.units[0].artifact().unwrap().executes, 1);
    f.now = 123;
    f.artifact_tick();
    assert_eq!(paid(&f), 2);
    let mut overkill = armed(&[GoldCollector], &[]);
    strike(&mut overkill, 1, 20000, true);
    assert_eq!(overkill.units[0].artifact().unwrap().executes, 0);

    let a = f.units[0].artifact_mut().unwrap();
    a.swings = 10000;
    a.executes = 10000;
    let mut blade = 0;
    let mut collector = 0;
    for seed in 0..10 {
        f.key = Random::seed(&[seed]).battle_key(2);
        f.artifact_income();
        let income = f.units[0].progress(0).unwrap().artifact_gold.unwrap();
        blade += i32::from(income.gambler);
        collector += i32::from(income.collector);
        f.units[0].artifact_mut().unwrap().swings = 0;
        f.artifact_income();
        assert_eq!(
            f.units[0].artifact().unwrap().income.collector,
            income.collector
        );
        f.units[0].artifact_mut().unwrap().swings = 10000;
    }
    assert!((blade - 6000).abs() < 400, "{blade}");
    assert!((collector - 25000).abs() < 600, "{collector}");
}

#[test]
fn artifact_hats_add_on_assist_and_carry_only_the_surviving_balance() {
    let mut f = armed(&[CappaJuice], &[]);
    let old = (f.units[0].bonus, f.units[0].power);
    let h = AugmentHistory {
        units: vec![HolderHistory {
            cell: 0,
            hats: Some(9),
            ..Default::default()
        }],
        ..Default::default()
    };
    f.seed_progress(
        [&[vec![CappaJuice]], &[]],
        [Some(&h), None],
        Default::default(),
    );
    assert_eq!((f.units[0].bonus, f.units[0].power), (old.0 + 9, old.1 + 9));
    f.units[0].artifact_takedown(false);
    assert_eq!(f.units[0].progress(0).unwrap().hats, Some(10));
    f.units[0].hp = 0;
    assert_eq!(f.units[0].progress(0).unwrap().hats, Some(8));
}

#[test]
fn artifact_periods_and_procs_preserve_packet_budgets() {
    let mut f = armed(
        &[AegisOfDawn, AegisOfDusk, StatikkShiv],
        &[SilvermereDawn, TitanicHydra, HorizonFocus],
    );
    f.units[0].hp -= 100;
    f.now = 5;
    f.artifact_tick();
    assert_eq!((f.units[0].armor, f.units[0].resist), (93, 113));
    assert_eq!((f.units[1].armor, f.units[1].resist), (87, 87));
    assert_eq!(f.pending[5][0].raw, 20);
    assert_eq!(f.units[0].hp, f.units[0].max - 82);
    f.units[0].attacks = 2;
    f.basic(0, 1);
    assert!(f.pending[6]
        .iter()
        .any(|h| h.raw == 58 && h.school == School::Magic));
    assert!(!f.units[1].susceptible(8));
    f.basic(1, 0);
    assert!(f.pending[6].iter().any(|h| h.stun == 3 && h.basic));
    f.now = 6;
    let hits = std::mem::take(&mut f.pending[6]);
    f.settle(hits);
    assert!(f.pending[7]
        .iter()
        .any(|h| h.raw == f.units[0].max * 30 / 100));
}
