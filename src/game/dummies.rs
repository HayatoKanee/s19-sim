//! Per-seat dummy state. A dummy consumes one free hex and no roster copy.
//! Fallback health and cell priorities are provisional. A measured opening
//! can instead supply the exact pre-equipment panel and cell in its history.
use super::{player::copies, rewards::Draw, seat::Seat, *};
use crate::{
    combat::{Dummy, Model},
    rules::Role,
    season::{
        armory::recommended,
        items::{grant, item, Holder},
    },
    study::SideInputs,
};

impl Seat {
    pub(super) fn dummy_lineup(
        &mut self,
        board: &[Piece],
        instruments: [Option<i32>; 2],
    ) -> Vec<Dummy> {
        let mut busy = board.iter().fold(0u32, |v, p| v | 1 << p.2);
        for tile in instruments.into_iter().flatten() {
            busy |= 1 << tile;
        }
        let mut out = vec![];
        for &source in self.account.cards() {
            let health = match source {
                // The tower scales by stage. No stage-specific panel has
                // been confirmed for this profile.
                70 => 650 * self.stage.clamp(1, 7) as i32,
                108 => self.converted_hp + 1150 * self.stage.saturating_sub(3) as i32,
                109 | 135 | 184 => 650,
                _ => continue,
            };
            let Some(cell) = (0i32..28)
                .filter(|c| busy & (1 << c) == 0)
                .min_by_key(|&c| {
                    (
                        if source == 109 { 3 - c / 7 } else { c / 7 },
                        (3 - c % 7).abs(),
                        c,
                    )
                })
            else {
                break;
            };
            busy |= 1 << cell;
            let items = if source == 135 {
                let mut pool = recommended(33).to_vec();
                self.items.shuffle(&mut pool);
                pool.truncate(2);
                pool
            } else {
                vec![]
            };
            out.push(Dummy {
                source,
                cell,
                health: health.max(1),
                armor: 0,
                resist: 0,
                items,
            });
        }
        out
    }
}

impl Player {
    pub(super) fn convert_team(&mut self, stock: &mut [i32; 94]) {
        let gear = self.named_items().unwrap();
        let c = self.career.as_mut().unwrap();
        let choices = c.choices(&self.board, &gear, self.level);
        let tags = c
            .account
            .cards()
            .iter()
            .filter_map(|&id| crate::season::catalog::card(id).unwrap().combat)
            .collect::<Vec<_>>();
        let active = crate::unit::deploy(
            &self.board,
            false,
            c.stage,
            100,
            &[],
            SideInputs {
                model: Model::Calibrated,
                choices,
                gear: &gear,
                augments: &tags,
                history: None,
                gambler_gold: &[],
            },
        );
        let bench_health = |p: &Piece, h: &Holder| {
            let s = &RULES.units[p.0];
            let base = if p.1 == 4 {
                crate::study::calibrated::health(p.0, s.hp[3])
            } else {
                s.hp[p.1 - 1]
            };
            let (flat, pct) = h
                .items
                .iter()
                .filter_map(|&n| item(n)?.gear)
                .fold((base, 100), |(a, b), g| {
                    (a + g.health(), b + g.health_pct())
                });
            flat * pct / 100
        };
        let total = active.iter().map(|u| u.max).sum::<i32>()
            + self
                .bench
                .iter()
                .zip(&c.bench)
                .map(|(p, h)| bench_health(p, h))
                .sum::<i32>()
            + c.overflow
                .iter()
                .map(|(p, h)| bench_health(p, h))
                .sum::<i32>();
        c.converted_hp = (total * 60 / 100).max(1);
        for (p, h) in self
            .board
            .drain(..)
            .zip(c.board.drain(..))
            .chain(self.bench.drain(..).zip(c.bench.drain(..)))
            .chain(c.overflow.drain(..))
        {
            stock[p.0] += copies(&p);
            for k in h.items {
                grant(&mut c.bag, k)
            }
            if h.boosts.contract {
                grant(&mut c.bag, 149)
            }
        }
        // The new unit uses the same three copies as any other two-star draw.
        let pool = RULES
            .units
            .iter()
            .filter(|s| {
                s.cost == 2
                    && s.role != Role::Tank
                    && (!s.gated || self.unlocked[s.key])
                    && stock[s.key] >= 3
            })
            .map(|s| s.key)
            .collect::<Vec<_>>();
        if pool.is_empty() {
            c.pending_rewards.push("non_tank_two_star".into());
        } else {
            let k = pool[c.rewards.below(pool.len())];
            c.draws.extend([Draw::Specific(k); 3]);
        }
    }
}
