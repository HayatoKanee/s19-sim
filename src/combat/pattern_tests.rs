use super::{
    review_tests::{amounts, cast, reviewed},
    *,
};

#[test]
fn cost_two_fourth_sheets_are_explicit_and_only_in_calibrated() {
    let health = [
        4212, 2574, 3510, 2574, 4446, 4446, 3510, 2574, 2574, 2574, 2574, 4446, 3510, 2574, 4446,
        2574, 3276, 2574,
    ];
    let attacks = [
        150, 150, 152, 120, 150, 150, 45, 90, 90, 105, 90, 150, 135, 90, 150, 126, 90, 135,
    ];
    for (n, (hp, ad)) in health.into_iter().zip(attacks).enumerate() {
        let k = n + 15;
        assert!(Model::Calibrated.fourth_sheet(k));
        assert!(!Model::ClientV4.fourth_sheet(k));
        let mut f = reviewed(&[k], 4, 1);
        let u = &mut f.units[0];
        assert_eq!(u.attack, ad, "base AD for {k}");
        assert_eq!(u.max, hp, "base HP for {k}");
        u.power = 100;
        u.bonus = 0;
        u.hp = hp - 1100;
        cast(&mut f);
        let hits = amounts(&f, 1);
        let total = hits.iter().sum::<i32>();
        match k {
            15 => assert_eq!((f.units[0].shield, total), (700, 305)),
            16 => {
                f.units[0].crit = 0;
                f.basic(0, 1);
                assert_eq!(amounts(&f, 1), [135; 3]);
            }
            17 => assert_eq!(total, 1030),
            18 => assert_eq!(total, 905),
            19 => {
                assert_eq!(f.units[0].brew(true), 85 + hp * 2 / 100);
                assert_eq!(f.units[0].brew(false), 170 + hp * 6 / 100);
            }
            20 => assert_eq!((f.units[0].hp, total), (hp - 200, 460)),
            21 => assert_eq!(total, 816),
            22 => assert_eq!(total, 1700),
            23 => assert_eq!(total, 762),
            24 => assert_eq!(f.units[0].support, 75),
            25 => assert_eq!(total, 1150),
            26 => assert_eq!(hits, [60; 10]),
            27 => assert_eq!(total, 925),
            28 => assert_eq!(total, 1970),
            29 => assert_eq!(
                (f.units[0].max, total),
                (hp + 475, 300 + (hp + 475) * 8 / 100)
            ),
            30 => assert_eq!(total, 1340),
            31 => {
                let pulses = f
                    .pending
                    .iter()
                    .flatten()
                    .filter(|h| h.raw == 197)
                    .collect::<Vec<_>>();
                assert_eq!(pulses.len(), 10);
                assert!(pulses.iter().all(|h| h.remainder == 5000));
                let exact: i32 = f
                    .pending
                    .iter()
                    .flatten()
                    .map(|h| h.raw * 10_000 + h.remainder)
                    .sum();
                assert_eq!(exact, (1975 + 6 * 75) * 10_000);
            }
            32 => assert_eq!(total, 1160),
            _ => unreachable!(),
        }
    }
    assert!(!Model::Calibrated.fourth_sheet(33));
}

#[test]
fn demon_aura_keeps_the_per_second_budget_and_phase_across_recasts() {
    let mut f = reviewed(&[45], 1, 1);
    f.now = 17;
    f.units[0].power = 125;
    cast(&mut f);
    let pulse = |f: &Fight, t| {
        f.units[0]
            .pulse_budget(Model::Calibrated, t)
            .map(|d| (d.whole(), d.fraction()))
    };
    assert_eq!(pulse(&f, 17), None);
    assert_eq!(pulse(&f, 18), None);
    assert_eq!(pulse(&f, 19), Some((12, 5000)));
    assert_eq!(pulse(&f, 20), None);
    assert_eq!(pulse(&f, 21), Some((12, 5000)));
    f.now = 34;
    cast(&mut f);
    assert_eq!(pulse(&f, 35), Some((15, 6250)));
    assert_eq!(pulse(&f, 36), None);
    let u = &f.units[0];
    assert_eq!(u.pulse_budget(Model::ClientV4, 36).unwrap().whole(), 31);
    assert_eq!(u.pulse_budget(Model::Cadence, 34).unwrap().whole(), 31);
}

#[test]
fn the_cone_reaches_a_second_rank_but_never_hits_behind() {
    let mut f = reviewed(&[15], 1, 4);
    for (u, c) in f.units.iter_mut().zip([24, 31, 37, 23, 17]) {
        u.cell = c;
    }
    cast(&mut f);
    assert_eq!(amounts(&f, 1), [80]);
    assert_eq!(amounts(&f, 2), [80]);
    assert_eq!(amounts(&f, 3), [80]);
    assert!(amounts(&f, 4).is_empty());
}

#[test]
fn field_contacts_read_the_current_board_and_stop_on_death() {
    let mut f = reviewed(&[26], 1, 2);
    f.units[0].cell = 31;
    f.units[1].cell = 24;
    f.units[2].cell = 0;
    let hp = f.units[1].hp;
    cast(&mut f);
    for j in 1..=3 {
        if j == 2 {
            f.units[1].cell = 1;
            f.units[2].cell = 24;
        }
        if j == 3 {
            f.units[0].hp = 0;
        }
        let hits = std::mem::take(&mut f.pending[j * 2]);
        f.now = j as i32 * 2;
        f.settle(hits);
    }
    assert_eq!(f.units[1].hp, f.units[2].hp);
    assert!(f.units[1].hp < hp);
}
#[test]
fn the_field_shares_a_half_second_clock_and_preserves_odd_budgets() {
    let mut f = reviewed(&[26, 11], 2, 1);
    for (v, p) in f.units.iter_mut().zip([31, 30, 24]) {
        v.cell = p;
        v.hp = 100;
        v.power = 100;
        v.max = 3000;
    }
    cast(&mut f);
    let hits = amounts(&f, 2);
    assert_eq!(hits.len(), 10);
    assert_eq!(hits.iter().sum::<i32>(), 225);
    for t in 1..=20 {
        f.now = t;
        f.periodic(0);
        f.units[0].gain(500, t);
        assert_eq!(f.units[0].mana, 0);
        assert_eq!(f.units[0].hp, 100 + 65 * (t / 2));
        assert_eq!(f.units[1].hp, 100 + 15 * (t / 2));
        assert_eq!(f.pending[t as usize].len(), usize::from(t % 2 == 0));
    }
    f.units[0].gain(500, 21);
    assert_eq!(f.units[0].mana, 5);
    assert!(f.units[0].action_lock < f.units[0].lock);
}

#[test]
fn poison_prefers_new_secondary_targets_and_does_not_refresh_on_each_tick() {
    let mut f = reviewed(&[28, 2], 2, 4);
    cast(&mut f);
    assert_eq!(amounts(&f, 2).iter().sum::<i32>(), 480);
    assert_eq!(amounts(&f, 3).iter().sum::<i32>(), 240);
    assert!(amounts(&f, 5).is_empty());
    for t in [1, 5] {
        f.now = t;
        let hits = std::mem::take(&mut f.pending[t as usize]);
        f.settle(hits);
        assert_eq!(f.units[2].traits().captivated, 25);
    }
    cast(&mut f);
    assert_eq!(amounts(&f, 5).iter().sum::<i32>(), 240);
}
#[test]
fn flurry_carries_half_charge_and_scales_only_the_ap_share() {
    for (ap, cycles, charge) in [(100, 2, 225), (118, 5, 576)] {
        let mut f = reviewed(&[16], 1, 1);
        cast(&mut f);
        let u = &mut f.units[0];
        u.charge = 0;
        u.power = ap;
        let mut total = 0;
        for t in 1..=cycles {
            u.recharge(t, 0, Model::Calibrated);
            total += std::mem::take(&mut u.charge);
        }
        assert_eq!(total, charge);
    }
}

#[test]
fn the_last_bomb_targets_the_focus_with_double_scaling() {
    let mut f = reviewed(&[32], 1, 4);
    f.units[0].bonus = 20;
    f.units[0].power = 150;
    cast(&mut f);
    let parts: Vec<_> = f.pending.iter().flatten().map(|h| (h.dst, h.raw)).collect();
    assert_eq!(parts, [(4, 184), (3, 184), (1, 369)]);
}
