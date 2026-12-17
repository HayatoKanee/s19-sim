use super::*;
use Gear::*;
fn scene(team: &[usize], gear: &[Vec<Gear>], opponents: &[usize], other: &[Vec<Gear>]) -> Fight {
    let pieces = |keys: &[usize]| {
        keys.iter()
            .enumerate()
            .map(|(i, &k)| Piece(k, 1, i as i32, vec![]))
            .collect::<Vec<_>>()
    };
    let left = pieces(team);
    let right = pieces(opponents);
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
            gear: [gear, other],
            ..Default::default()
        },
        Some(Ledger {
            damage: Some(vec![]),
            ..Default::default()
        }),
    )
}

#[test]
fn kraken_snapshots_before_the_swing_and_buff_applies_to_subsequent_channels() {
    let mut f = scene(&[30], &[vec![Kraken]], &[0], &[]);
    let u = &mut f.units[0];
    u.crit = 0;
    u.bonus = 0;
    u.power = 100;
    let ad = u.attack;
    f.basic(0, 1);
    assert_eq!(f.units[0].ad_x2(), 207);
    f.basic(0, 1);
    assert_eq!(f.units[0].ad_x2(), 214);
    let shots = f
        .pending
        .iter()
        .flatten()
        .map(|h| h.raw * 10000 + h.remainder)
        .collect::<Vec<_>>();
    assert_eq!(shots, [ad * 10000, ad * 10350]);
    for q in &mut f.pending {
        q.clear();
    }
    f.units[0].stack_kraken(true);
    super::review_tests::cast(&mut f);
    let bullets = f.pending.iter().flatten().collect::<Vec<_>>();
    assert_eq!(bullets.len(), 10);
    // (310 * 1.105 + 40) / 10 = 38.255
    assert!(bullets
        .iter()
        .all(|h| (h.raw, h.remainder, h.critical) == (38, 2550, false)));
    assert_eq!(f.units[0].ad_x2(), 221);
}

#[test]
fn channel_crit_is_applied_once_to_each_direct_and_secondary_packet() {
    for key in [30, 31] {
        let mut f = scene(&[key], &[vec![Infinity]], &[0], &[]);
        let u = &mut f.units[0];
        u.crit = 100;
        u.bonus = 0;
        u.power = 100;
        let pct = u.crit_percent();
        f.teams[0].special.fan_stars = Some(4);
        super::review_tests::cast(&mut f);
        let shots = f.pending.iter().flatten().collect::<Vec<_>>();
        assert_eq!(shots.len(), if key == 30 { 10 } else { 17 });
        assert!(shots.iter().all(|h| h.critical));
        let total = shots
            .iter()
            .map(|h| h.raw * 10000 + h.remainder)
            .sum::<i32>();
        assert_eq!(
            total,
            if key == 30 { 350 } else { 550 + 6 * 20 + 45 } * pct * 100
        );
    }
}

#[test]
fn emblems_count_unique_units_while_bonuses_are_personal() {
    let mut gear = vec![
        vec![ArcanistEmblem],
        vec![ArcanistEmblem],
        vec![ArcanistEmblem],
        vec![],
    ];
    let f = scene(&[6, 6, 14, 4], &gear, &[13], &[]);
    assert_eq!(f.units[0].power, 150);
    assert_eq!(f.units[1].power, 150);
    assert_eq!(f.units[3].power, 112);
    gear[1].clear();
    let f = scene(&[6, 6, 14, 4], &gear, &[13], &[]);
    assert_eq!(f.units[1].power, 112);
    let f = scene(&[27, 6], &[vec![], vec![RenegadeEmblem]], &[13], &[]);
    assert!(f.units[0].study.as_ref().unwrap().spell_crit);
    assert_eq!(f.units[0].crit_percent(), 152);
    let f = scene(&[27, 6], &[vec![RenegadeEmblem], vec![]], &[13], &[]);
    assert!(f.units[0].study.as_ref().is_none_or(|s| !s.spell_crit));
}
#[test]
fn song_refreshes_only_its_residual_and_drops_on_time() {
    let mut f = scene(
        &[6, 7, 19, 16, 25],
        &[vec![], vec![], vec![], vec![KdaEmblem], vec![KdaEmblem]],
        &[13],
        &[],
    );
    assert_eq!(f.units[0].cap, 92);
    assert_eq!(f.units[0].shield, 84);
    let enemy = f.split;
    f.now = 2;
    f.settle(vec![Hit {
        school: School::True,
        ..Hit::new(enemy, 0, 42, false)
    }]);
    assert_eq!(f.units[0].shield, 42);
    for _ in 0..2 {
        f.team_tick(32);
        assert_eq!(f.units[0].shield, 84);
    }
    f.team_tick(64);
    assert_eq!(f.units[0].shield, 0);
}
#[test]
fn stage_actors_keep_slots_separate_and_do_not_inflate_player_damage() {
    let mut f = scene(&[8, 11, 17], &[], &[1, 8, 22], &[]);
    assert_eq!(f.summons.len(), 3);
    let id = f.summons.iter().find(|a| a.kind == "idol").unwrap().index;
    assert_eq!(f.survivors(0), 3);
    assert_eq!(f.units[id].hp, 1350);
    assert_eq!(f.units[id].cell, 31);
    assert_eq!(f.available(0).len(), 4);
    f.now = 3;
    let tile = f.units[0].cell;
    f.settle(vec![Hit {
        school: School::True,
        ..Hit::new(3, 0, 10000, false)
    }]);
    assert!(f.units[0].fading);
    assert_eq!(f.summons.iter().filter(|r| r.born.is_some()).count(), 1);
    f.now = 9;
    f.settle(vec![Hit {
        school: School::True,
        ..Hit::new(3, 0, 10000, false)
    }]);
    let ghoul = f
        .summons
        .iter()
        .find(|a| a.kind == "ghoul" && a.born == Some(9))
        .unwrap();
    assert_eq!(f.side(ghoul.index), 1);
    assert_eq!(ghoul.cell, Some(tile));
    assert_eq!(f.survivors(1), 3);
    assert_eq!(f.available(1).len(), 4);
    assert_eq!(f.teams[1].execute, 1);
    for victim in 1..=2 {
        f.settle(vec![Hit {
            school: School::True,
            ..Hit::new(3, victim, 10000, false)
        }]);
    }
    assert_eq!(f.available(1).len(), 5);
    assert_eq!(f.survivors(0), 0);
    assert_eq!(f.available(0), [id]);
}

#[test]
fn ricochet_and_true_damage_never_recurse_and_secondary_hits_are_not_primary() {
    let mut f = scene(
        &[1, 30, 44],
        &[vec![TrueDamageEmblem], vec![TrueDamageEmblem], vec![]],
        &[4, 6, 8],
        &[],
    );
    f.now = 1;
    f.settle(vec![Hit {
        trigger: Trigger::Attack,
        basic: true,
        ..Hit::new(0, 4, 200, false)
    }]);
    assert_eq!(f.pending[2].len(), 2);
    assert!(f.pending[2].iter().all(|p| p.trigger == Trigger::Effect));
    assert!(f.pending[2].iter().any(|p| p.raw == 44));
    assert!(f.pending[2].iter().any(|p| p.school == School::True));
    f.now = 2;
    let wave = std::mem::take(&mut f.pending[2]);
    f.settle(wave);
    assert!(f.pending[3].is_empty());
    assert_eq!(f.ledger.unwrap().contacts.len(), 1);
}

#[test]
fn support_range_includes_the_holder_and_visible_same_row_neighbors() {
    let f = scene(
        &[8, 13, 14, 27],
        &[vec![ChaliceOfPower, ZekesHerald, RanduinsOmen]],
        &[6],
        &[],
    );
    let g = scene(&[8, 13, 14, 27], &[], &[6], &[]);
    for j in 0..4 {
        assert_eq!(f.units[j].power - g.units[j].power, 25 * i32::from(j <= 2));
        assert_eq!(f.units[j].armor - g.units[j].armor, 33 * i32::from(j <= 1));
        assert_eq!(
            f.units[j].tempo - g.units[j].tempo,
            round(f.units[j].stats().speed * 33) * i32::from(j <= 2)
        );
    }
}

#[test]
fn spirit_link_and_ambient_spell_reduction_preserve_auditable_amounts() {
    let mut f = scene(&[6], &[], &[60, 83], &[]);
    f.now = 1;
    f.units[1].resist = 0;
    f.settle(vec![Hit {
        trigger: Trigger::Cast,
        ..Hit::new(0, 1, 100, true)
    }]);
    let hit = &f.ledger.as_ref().unwrap().damage.as_ref().unwrap()[0];
    assert_eq!(
        (
            hit.durability_sources.ensemble,
            hit.after_defense,
            hit.transferred,
            hit.contact.hp_lost
        ),
        (6, 94, 65, 29)
    );
    assert_eq!(f.pending[2][0].dst, 2);
    assert_eq!(f.pending[2][0].raw, 65);
}

#[test]
fn copies_take_half_hp_from_the_holder_but_only_combat_loadouts() {
    let mut f = scene(&[91], &[vec![Rod, Deathcap, RadiantShojin]], &[0], &[]);
    assert_eq!(f.summons.len(), 2);
    let k = f.summons[0].index;
    assert!(!f.units[k].wears(Rod));
    assert!(f.units[k].wears(Deathcap) && f.units[k].wears(RadiantShojin));
    assert_eq!(f.units[k].max, f.units[0].max / 2);
    assert_eq!(f.survivors(0), 1);
    assert_eq!(f.units.len(), 4);
    f.units[1].resist = 0;
    f.units[k].crit = 0;
    f.units[k].power = 100;
    f.units[k].amp = 100;
    f.trigger = Trigger::Cast;
    f.cast(k, 1, &[1]);
    f.now = 2;
    let h = std::mem::take(&mut f.pending[2]);
    f.settle(h);
    assert_eq!(f.units[k].dealt, 8 * 37);
    assert_eq!(f.units[1].stun, 0);
    let mut f = scene(&[91], &[vec![HyperpopEmblem, WitsEnd]], &[0], &[]);
    let k = f.summons[1].index;
    assert!(!f.units[k].wears(WitsEnd));
    assert!(f.units[k].wears(HyperpopEmblem));
    f.units[1].resist = 0;
    f.trigger = Trigger::Cast;
    f.cast(0, 1, &[1]);
    f.now = 2;
    let h = std::mem::take(&mut f.pending[2]);
    f.settle(h);
    assert_eq!(f.units[1].stun, 4);
}

#[test]
fn too_many_births_cannot_overwrite_the_live_board() {
    let mut team = [0; 28];
    team[0] = 91;
    let items = vec![vec![ZzrotPortal]; 28];
    let f = scene(&team, &items, &team, &items);
    assert!(f.summons.is_empty());
    assert_eq!(f.units.len(), 56);
}

#[test]
fn isolated_tank_and_bonus_health_discard_neighbors_and_base_health() {
    let a = scene(&[33], &[], &[0], &[]);
    let b = scene(&[33, 0], &[], &[0], &[]);
    assert_eq!(a.units[0].armor, b.units[0].armor + 25);
    assert_eq!(a.units[0].resist, b.units[0].resist + 25);
    let c = scene(&[50], &[vec![Warmog]], &[0], &[]);
    assert_eq!(c.units[0].study.as_ref().unwrap().personal.durability, 15);
    let mut d = scene(&[53], &[], &[0], &[]);
    let u = &mut d.units[0];
    u.hp = u.max / 2;
    u.heal(100, 1);
    u.protect_for(150, 1, 4);
    u.shield = 0;
    u.hp = u.max / 3;
    u.low_guard(5);
    assert_eq!((u.shield, u.expires), (100, 21));
    u.shield = 0;
    u.heal(15, 10);
    u.low_guard(10);
    assert_eq!(u.shield, 0);
}

#[test]
fn attack_visibility_stops_at_the_mist_boundary_and_debuff_sources_are_distinct() {
    let mut f = scene(&[75], &[], &[0], &[]);
    f.units[1].mana = 0;
    f.now = 47;
    f.study_aim(1, &[0], 0);
    assert_eq!(f.units[1].target, None);
    f.now = 48;
    f.study_aim(1, &[0], 0);
    assert_eq!(f.units[1].target, Some(0));
    let mut f = scene(&[89], &[], &[0, 1], &[]);
    let ad = f.units[0].bonus;
    for j in [1, 1, 2, 2] {
        f.unique_impact(0, j, 25);
    }
    assert_eq!(f.units[0].bonus, ad + 16);
    assert_eq!(f.units[1].bonus, -8);
    let mut f = scene(&[85, 78], &[], &[0], &[]);
    f.unique_impact(0, 2, 2000);
    f.unique_impact(2, 0, 1000);
    assert_eq!(f.teams[0].counters.extra_heat, 0);
    f.unique_impact(2, 0, 1500);
    f.unique_impact(1, 2, 500);
    assert_eq!(f.teams[0].counters.extra_heat, 1);
    assert_eq!(f.teams[0].counters.score, 3500);
}

#[test]
fn frenzy_affects_the_whole_team_only_once_and_tango_uses_the_closest() {
    let mut f = scene(&[81, 0], &[], &[0], &[]);
    let base = f.units[1].tempo;
    let hp = f.units[1].max;
    f.units[1].hp -= 100;
    f.team_tick(4);
    assert_eq!(f.units[1].hp, hp - 100 + hp * 8 / 1000);
    f.units[0].casts = 4;
    f.disco_cast(0);
    assert_eq!(f.units[1].tempo, base);
    f.units[0].casts = 5;
    f.disco_cast(0);
    f.disco_cast(0);
    assert_eq!(
        f.units[1].tempo,
        base + round(f.units[1].stats().speed * 125)
    );
    let mut f = scene(&[86, 0, 1], &[], &[0], &[]);
    assert_eq!(f.teams[0].special.partner, Some(1));
    f.units[1].crit = 0;
    f.basic(1, 3);
    for t in 0..=2 {
        f.now = t as i32;
        let h = std::mem::take(&mut f.pending[t]);
        f.settle(h);
    }
    assert_eq!((f.units[3].burn_src, f.units[3].burn), (Some(1), 13));
}

#[test]
fn second_cost_discount_at_eight_seconds_precedes_the_shield_breakpoint() {
    let mut f = scene(&[6, 19, 39, 31], &[], &[17], &[]);
    f.units[0].mana = 78;
    f.units[2].mana = 36;
    f.team_tick(31);
    assert_eq!((f.units[0].cap, f.units[2].cap), (92, 37));
    assert_eq!(f.units[0].shield, 0);
    for _ in 0..2 {
        f.team_tick(32);
        assert_eq!(
            (f.units[0].mana, f.units[0].cap, f.units[0].shield),
            (78, 84, 0)
        );
        assert_eq!(
            (f.units[2].mana, f.units[2].cap, f.units[2].overflow),
            (34, 34, 0)
        );
        assert!(f.units[2].ready(32));
        assert_eq!(f.units[3].cap, 50);
    }
    f.team_tick(64);
    assert_eq!(f.units[0].cap, 84);
    let mut duo = scene(&[6, 39], &[], &[17], &[]);
    duo.team_tick(32);
    assert_eq!((duo.units[0].cap, duo.units[1].cap), (100, 40));
}
