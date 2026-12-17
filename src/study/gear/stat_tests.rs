//! Locked numerical checks. Only neutral panel values are asserted here.
//! These fixtures come from the archived 19.1C audit, not serialized units.
use super::TABLE;
use crate::{
    rules::{Role, RULES},
    season::items::item,
    study::{calibrated, heroes, Model},
    unit::{Unit, BASE_CRIT},
};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Panel {
    key: usize,
    cost: i32,
    hp: Vec<i32>,
    ad: Vec<i32>,
    speed: i32,
    armor: i32,
    resist: i32,
    reach: i32,
    start: i32,
    cap: i32,
    crit: Option<i32>,
    role: Option<Role>,
    gated: Option<bool>,
    supply: Option<i32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    id: u16,
    values: BTreeMap<String, i32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    roster: Vec<Panel>,
    overrides: Vec<Panel>,
    items: Vec<Item>,
}
static REFERENCE: LazyLock<Reference> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../tests/fixtures/stats-19.1c.json")).unwrap()
});

fn panel(p: &Panel, alternate: bool) {
    let k = p.key;
    let hero = alternate && !matches!(k, 61 | 67);
    let s = if hero {
        heroes::sheet(k)
    } else {
        &RULES.units[k]
    };
    assert_eq!(s.key, k);
    assert_eq!(s.cost, p.cost, "cost {k}");
    assert_eq!(
        (s.speed, s.reach, s.armor, s.resist),
        (p.speed, p.reach, p.armor, p.resist),
        "panel {k}"
    );
    if alternate && k == 61 {
        // The alternate sheet lists 30/90. The live transformation carries
        // the old meter and clamps it. There is no second spawn at 30.
        for old in [0, p.start, 80, s.cap] {
            let mut u = Unit {
                key: k,
                hp: 600,
                max: 1000,
                mana: old,
                cap: s.cap,
                ..Default::default()
            };
            u.change_form();
            assert_eq!((u.mana, u.cap), (old.min(p.cap), p.cap));
        }
    } else {
        assert_eq!((s.start, s.cap), (p.start, p.cap), "mana {k}");
    }
    if !alternate {
        assert_eq!(s.role, p.role.unwrap(), "role {k}");
        assert_eq!(
            (s.gated, s.supply),
            (p.gated.unwrap(), p.supply.unwrap()),
            "pool {k}"
        );
        if let Some(crit) = p.crit {
            assert_eq!(BASE_CRIT, crit, "crit {k}");
        }
    }
    let tiers = 3 + usize::from(Model::Calibrated.fourth_sheet(k));
    assert_eq!((p.hp.len(), p.ad.len()), (tiers, tiers));
    for tier in 0..tiers {
        let (hp, ad) = if tier < 3 {
            (s.hp[tier], calibrated::attack(k, tier, s.ad[tier]))
        } else if hero {
            (s.hp[3], heroes::fourth(k))
        } else {
            (calibrated::health(k, s.hp[3]), calibrated::FOUR_AD[k])
        };
        assert_eq!(
            (hp, ad),
            (p.hp[tier], p.ad[tier]),
            "key {k} star {} alternate {alternate}",
            tier + 1
        );
    }
}

#[test]
fn neutral_panels_and_alternatives() {
    assert_eq!(REFERENCE.roster.len(), 94);
    for (k, p) in REFERENCE.roster.iter().enumerate() {
        assert_eq!(k, p.key);
        panel(p, false);
    }
    assert_eq!(
        REFERENCE
            .overrides
            .iter()
            .map(|r| r.key)
            .collect::<Vec<_>>(),
        [0, 4, 6, 8, 9, 15, 29, 61, 67]
    );
    for p in &REFERENCE.overrides {
        panel(p, true);
    }
}

#[test]
fn gear_audit_matches_named_entries_and_has_no_unlisted_static_bonuses() {
    let mut covered = 0;
    assert_eq!(REFERENCE.items.len(), 139);
    let mut last = 0;
    for row in &REFERENCE.items {
        assert!(last < row.id);
        last = row.id;
        let g = item(row.id).unwrap().gear.unwrap();
        let actual = serde_json::to_value(&TABLE[&g].1).unwrap();
        let values: BTreeMap<String, i32> = serde_json::from_value(actual).unwrap();
        let nonzero: BTreeMap<_, _> = values.into_iter().filter(|(_, v)| *v != 0).collect();
        assert_eq!(nonzero, row.values, "item {} {g:?}", row.id);
        covered += row.values.len();
    }
    assert_eq!(covered, 348);
}
