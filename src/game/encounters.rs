//! Encounter effects outside of combat. Reserve locked cards at the time of
//! the grant so that the shop and other seats see the correct remaining stock.
use super::*;
use crate::season::{armory::recommended, encounters::TOURS, items::Holder};

impl Game {
    pub(super) fn encounter_starters(&mut self) {
        let event = self.profile.as_ref().and_then(|c| c.encounter);
        if !matches!(event, Some(18 | 22)) {
            return;
        }
        for p in &mut self.players {
            let candidates = RULES
                .units
                .iter()
                .filter(|u| !u.gated && self.stock[u.key] > 0)
                .filter(|u| {
                    if event == Some(18) {
                        u.cost == 5
                    } else {
                        u.cost == 1 && TOURS.iter().any(|&g| u.has(g))
                    }
                })
                .map(|u| u.key)
                .collect::<Vec<_>>();
            let c = p.career.as_mut().unwrap();
            if event == Some(18) {
                let key = candidates[c.loot.below(candidates.len())];
                let items = recommended(key);
                let item = items[c.loot.below(items.len())];
                self.stock[key] -= 1;
                c.attraction = Some((key, item));
            } else {
                let members = sample(candidates, 3, &mut c.loot);
                for key in members {
                    self.stock[key] -= 1;
                    p.receive(key);
                }
            }
        }
    }
}

impl Player {
    pub(super) fn encounter_round(&mut self, cfg: &Config, stage: usize, round: usize) {
        let c = self.career.as_mut().unwrap();
        if round == 1 && (2..=7).contains(&stage) {
            match cfg.encounter {
                Some(13) => {
                    let extra = cfg.gold_subscription[stage - 2].unwrap();
                    self.gold += extra;
                    c.subscription_paid += extra;
                }
                Some(23) => {
                    let bonus = stage as i32 + 2;
                    c.account.free_rolls += bonus;
                    c.subscription_paid += bonus;
                }
                _ => (),
            }
        }
        if (stage, round) == (4, 6) {
            c.attraction_ready = c.attraction.is_some();
        }
    }

    pub(super) fn release_attraction(&mut self) {
        let Some(c) = self.career.as_ref().filter(|c| c.attraction_ready) else {
            return;
        };
        let Some((key, item)) = c.attraction else {
            return;
        };
        if self.bench.len() >= 9 && self.pairs(key) < 2 {
            return;
        }
        let c = self.career.as_mut().unwrap();
        c.attraction = None;
        c.attraction_ready = false;
        let mut holder = Holder::default();
        holder
            .attach(key, item)
            .expect("recommended for an empty holder");
        self.receive_equipped(key, 1, holder);
    }
}

impl Game {
    pub(super) fn scuttle_loot(
        &mut self,
        seat: usize,
        result: &crate::combat::ResultData,
        observed: bool,
    ) {
        let (stage, round) = self.round();
        let (hp, max_hp) = result
            .summons
            .iter()
            .filter(|s| s.kind == "scuttle" && s.side == 1)
            .fold((0, 0), |(h, m), s| {
                (h + result.summary[s.index].0.max(0), m + s.max_hp)
            });
        debug_assert!(max_hp > 0);
        let p = &mut self.players[seat];
        let c = p.career.as_mut().unwrap();
        let drop = crate::season::scuttle::Payout::resolve(
            stage,
            round,
            hp,
            max_hp,
            observed,
            &mut c.loot,
        );
        let mut grant = crate::season::economy::Grant::default();
        c.bonus_grey(drop.opened.len(), 0, &mut grant);
        p.gold += grant.gold;
        if hp > 0 && stage > 1 {
            p.hp += result.signed.min(0) - result.draw_loss;
        }
        self.season_reward(seat, &drop.rewards);
        self.players[seat]
            .career
            .as_mut()
            .unwrap()
            .scuttles
            .push(drop);
    }
}
