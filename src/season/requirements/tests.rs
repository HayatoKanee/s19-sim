use super::*;
use crate::rng::Random;
use crate::season::{
    catalog::{card, CARDS},
    lobby::{Config, Offers, Plan},
};
use Tier::*;
fn meets(id: u16, stage: usize, s: &Position) -> bool {
    card(id).unwrap().can_offer(stage, &[], None, Some(s))
}

#[test]
fn requirements_match_the_archived_boundaries() {
    let conditional = CARDS.iter().filter(|a| a.conditional).collect::<Vec<_>>();
    assert_eq!(conditional.len(), 72);
    let mut s = Position {
        health: 100,
        ..Default::default()
    };
    for (ids, group, start, end) in [
        (&[12][..], 22, 2, 3),
        (&[23, 273], 13, 3, 4),
        (&[35], 18, 2, 3),
        (&[56], 17, 2, 4),
        (&[62], 23, 2, 3),
        (&[76, 305], 4, 2, 4),
        (&[83], 15, 3, 5),
        (&[113], 10, 3, 3),
        (&[128], 20, 2, 3),
        (&[155, 214, 276], 0, 3, 5),
        (&[246], 2, 3, 5),
        (&[250], 5, 2, 4),
        (&[256, 280], 6, 1, 3),
        (&[259], 6, 3, 7),
        (&[270], 16, 2, 3),
        (&[288], 21, 2, 4),
        (&[316], 7, 3, 5),
        (&[349], 10, 3, 5),
    ] {
        for &id in ids {
            for (stage, min) in [(3, start), (4, end)] {
                for n in [min - 1, min, min + 1] {
                    s.groups[group] = if group == 10 { 1 } else { n };
                    s.kda_stars = if group == 10 { n } else { 0 };
                    assert_eq!(meets(id, stage, &s), n >= min, "{id} at {stage} with {n}");
                }
            }
        }
    }
    for (id, group, min) in [
        (147, 0, 5),
        (149, 2, 5),
        (151, 6, 3),
        (152, 7, 3),
        (154, 10, 7),
        (249, 22, 2),
        (255, 20, 2),
        (330, 23, 2),
        (78, 24, 1),
    ] {
        for stage in card(id).unwrap().stages.iter().copied() {
            for n in [min - 1, min] {
                s.groups[group] = if group == 10 { 1 } else { n };
                s.kda_stars = n;
                assert_eq!(
                    meets(id, stage, &s),
                    n >= min || stage == 2,
                    "{id} at {stage}"
                );
            }
        }
    }
    for (id, group) in [
        (17, 15),
        (18, 15),
        (102, 15),
        (110, 15),
        (140, 15),
        (175, 15),
        (185, 15),
        (186, 15),
        (187, 15),
        (198, 15),
        (202, 15),
        (297, 15),
        (298, 15),
        (111, 17),
        (112, 17),
        (303, 17),
        (313, 21),
        (314, 21),
    ] {
        for n in 2..=3 {
            s.groups[group] = n;
            assert_eq!(meets(id, card(id).unwrap().stages[0], &s), n < 3);
        }
    }
    for (id, limit) in [(116, 40), (152, 50), (248, 42)] {
        s.health = limit - 1;
        assert!(!meets(id, 4, &s));
        s.health = limit;
        assert!(meets(id, 4, &s));
    }
    for (id, cost) in [(163, 5), (164, 8), (165, 14), (166, 8), (167, 12)] {
        let stage = card(id).unwrap().stages[0];
        s.gold = cost - 1;
        assert!(!meets(id, stage, &s));
        s.gold = cost;
        assert!(meets(id, stage, &s));
    }
    for (next, loan, raise) in [
        (None, false, false),
        (Some(Silver), false, true),
        (Some(Gold), true, true),
        (Some(Prismatic), true, false),
    ] {
        s.next_tier = next;
        assert_eq!(meets(68, 2, &s), loan);
        assert_eq!(meets(69, 3, &s), loan);
        assert_eq!(meets(191, 3, &s), raise);
    }
}

#[test]
fn frozen_offers_filter_every_refresh_and_keep_recorded_overrides() {
    let mut tested = std::collections::BTreeSet::new();
    let mut state = Position {
        health: 90,
        ..Default::default()
    };
    let mut rng = Random::seed(&[981]);
    for i in 0..=1 {
        if i == 1 {
            state.sampling_tables = true;
            state.groups = [7; 27];
            state.kda_stars = 8;
            state.next_tier = Some(Gold);
            state.gated = 2;
            state.gold = 40;
            state.bare = 4;
            state.shared = 4;
            state.same = 7;
            state.managers = true;
            state.melee_gear = 2;
        }
        for stage in 2..=4 {
            for tier in [Silver, Gold, Prismatic] {
                for _ in 0..400 {
                    let mut visible = Offers::for_position(
                        stage,
                        None,
                        Some(tier),
                        &[],
                        None,
                        Some(&state),
                        &mut rng,
                    );
                    visible.bonus_refresh = [true; 3];
                    for round in 0..3 {
                        for slot in 0..3 {
                            if round > 0 {
                                visible.replace(slot).unwrap();
                            }
                            let id = visible.visible[slot];
                            assert!(meets(id, stage, &state));
                            tested.insert(id);
                        }
                    }
                }
            }
        }
    }
    let absent = (1..=350)
        .filter(|id| !tested.contains(id))
        .collect::<Vec<_>>();
    assert!(absent.is_empty(), "{absent:?}");
    state.sampling_tables = false;
    assert!(!meets(97, 4, &state));
    for fixed in [97, 163, 185, 191] {
        let a = card(fixed).unwrap();
        let offer = Offers::for_position(
            a.stages[0],
            Some(fixed),
            Some(a.tier),
            &[],
            None,
            Some(&state),
            &mut rng,
        );
        assert_eq!(offer.visible, [fixed]);
        assert!(!offer.replaceable(0));
    }
}

#[test]
fn loans_and_upgrades_are_personal_and_last_one_pick() {
    let mut cfg = Config {
        tiers: Some([Gold; 3]),
        seats: vec![
            Plan {
                picks: [Some(68), Some(191), Some(3)],
                ..Default::default()
            },
            Plan {
                picks: [Some(203), Some(99), Some(320)],
                ..Default::default()
            },
            Plan {
                picks: [Some(95), Some(191), Some(3)],
                bonus_augment: Some(68),
                ..Default::default()
            },
        ],
        ..Config::tables()
    };
    assert_eq!(cfg.draw(33).unwrap().unwrap().tiers, [Gold; 3]);
    cfg.tiers = None;
    for seed in 0..128 {
        assert_eq!(cfg.draw(seed).unwrap().unwrap().tiers, [Gold; 3]);
    }
    cfg.seats[1].picks[2] = Some(319);
    assert!(cfg.draw(33).is_err());
    cfg.seats.truncate(1);
    cfg.tiers = Some([Gold, Silver, Gold]);
    assert!(cfg.check().is_err());
    cfg.tiers = Some([Gold, Gold, Prismatic]);
    assert!(cfg.check().is_err());
}
