//! Career rewards enter the shared stock ledger after all pairs (including a
//! ghost) have consumed the current opening. A full bench delays the draw.
use super::*;
use crate::season::{armory::Kind, items, quests::guest_mask};
use seat::Seat;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Draw {
    Any,
    Fourcing,
    Tier(i32),
    Pair(i32),
    Triple(i32),
    Distinct {
        cost: i32,
        remaining: u8,
        seen: [u64; 2],
    },
    Group(usize),
    Member,
    Specific(usize),
    Ranked(usize, usize),
}
impl Draw {
    pub(super) fn distinct(cost: i32, remaining: u8) -> Self {
        Self::Distinct {
            cost,
            remaining,
            seen: [0; 2],
        }
    }
}
impl Seat {
    pub(super) fn offer_armory(&mut self, k: Kind) {
        self.armory.offer(k, &mut self.rewards);
    }
}
impl Game {
    pub(super) fn queue_recruits(&mut self, owner: usize, enemy: usize, mut slots: u32) {
        while slots != 0 {
            let i = slots.trailing_zeros() as usize;
            slots &= slots - 1;
            let key = self.players[enemy].board[i].0;
            self.players[owner]
                .career
                .as_mut()
                .unwrap()
                .draws
                .push(Draw::Specific(key));
        }
    }
}
impl Player {
    pub(super) fn distribute(&mut self, stock: &mut [i32; 94]) {
        self.release_attraction();
        let Some(c) = &mut self.career else { return };
        while self.bench.len() < 9 && !c.overflow.is_empty() {
            let (p, h) = c.overflow.remove(0);
            self.bench.push(p);
            c.bench.push(h);
        }
        if c.draws.is_empty() {
            self.align_bench();
            return;
        }
        let mut draws = std::mem::take(&mut c.draws);
        draws.reverse();
        let group = guest_mask(c.collab).unwrap();
        while let Some(draw) = draws.pop() {
            let rank = match draw {
                Draw::Ranked(_, rank) => rank,
                Draw::Triple(_) => 3,
                Draw::Pair(_) => 2,
                _ => 1,
            };
            let copies = [1, 3, 9][rank - 1];
            let pool = RULES
                .units
                .iter()
                .filter(|v| {
                    let k = v.key;
                    let eligible = match draw {
                        Draw::Tier(cost) | Draw::Pair(cost) | Draw::Triple(cost) => v.cost == cost,
                        Draw::Distinct { cost, seen, .. } => {
                            v.cost == cost && seen[k / 64] & (1 << (k % 64)) == 0
                        }
                        Draw::Group(g) => v.has(g),
                        Draw::Member => group & (1 << k) != 0,
                        Draw::Specific(want) | Draw::Ranked(want, _) => want == k,
                        Draw::Any => true,
                        Draw::Fourcing => v.cost == 4,
                    };
                    eligible
                        && (matches!(draw, Draw::Specific(_) | Draw::Ranked(..))
                            || !v.gated
                            || self.unlocked[k])
                        && stock[k] >= copies
                        && (self.bench.len() < 9
                            || ((rank < 3 || v.cost == 1)
                                && (rank != 2
                                    || !self
                                        .career
                                        .as_ref()
                                        .unwrap()
                                        .account
                                        .cards()
                                        .contains(&44))
                                && self
                                    .board
                                    .iter()
                                    .chain(&self.bench)
                                    .filter(|p| p.0 == k && p.1 == rank)
                                    .count()
                                    >= 2))
                })
                .map(|s| s.key)
                .collect::<Vec<_>>();
            let c = self.career.as_mut().unwrap();
            if pool.is_empty() {
                c.draws.push(draw);
                continue;
            }
            let key = pool[c.rewards.below(pool.len())];
            stock[key] -= copies;
            if draw == Draw::Fourcing {
                self.receive_equipped(
                    key,
                    rank,
                    items::Holder {
                        fourcing: true,
                        ..Default::default()
                    },
                );
            } else {
                self.receive_ranked(key, rank);
            }
            if let Draw::Distinct {
                cost,
                remaining,
                mut seen,
            } = draw
            {
                if remaining > 1 {
                    seen[key / 64] |= 1 << (key % 64);
                    draws.push(Draw::Distinct {
                        cost,
                        remaining: remaining - 1,
                        seen,
                    });
                }
            }
        }
        self.align_bench();
    }

    pub(super) fn planning_rewards(&mut self) {
        let Some(c) = &mut self.career else { return };
        c.special_items(&self.board);
        if self.board.iter().any(|v| v.0 == 74) && c.contract_due <= c.fights {
            items::grant(&mut c.bag, 149);
            c.contract_due = c.fights + 4;
        }
        if !self.board.iter().any(|v| v.0 == 31) {
            return;
        }
        if c.three_stars >= 1 && c.fan_tier == 0 {
            items::grant(&mut c.bag, 146);
            c.fan_tier = 1;
        }
        if c.three_stars >= 4 && c.fan_tier == 1 {
            for _ in 0..5 {
                c.offer_armory(Kind::Component)
            }
            c.fan_tier = 2;
        }
    }

    /// Resolve once from the shop left by planning. Currency is available
    /// at combat start. Unit draws wait until the current board is unlocked.
    pub(super) fn shop_reward(&mut self) {
        use crate::season::hands::{self, Hand, Prize};
        let c = self.career.as_mut().unwrap();
        if !std::mem::take(&mut c.rolled) {
            return;
        }
        let Some(stars) = self.board.iter().filter(|v| v.0 == 86).map(|v| v.1).max() else {
            return;
        };
        let Some(result) = hands::resolve(&self.shop, stars, c.five_paid, &mut c.hand_rng) else {
            return;
        };
        c.last_hand = Some(result);
        c.five_paid |= result.hand == Hand::Five;
        match result.prize {
            Prize::Gold(g) => self.gold += g,
            Prize::Cost(cost) => c.draws.push(Draw::Tier(cost)),
            Prize::FourAndThree => c.draws.extend([Draw::Tier(4), Draw::Tier(3)]),
            Prize::Component => items::grant(&mut c.bag, 1 + c.hand_rng.below(8) as u16),
            Prize::PairAndAnvil => {
                self.gold += 5;
                c.draws.extend([Draw::Specific(86); 2]);
                c.offer_armory(Kind::Component);
            }
            Prize::CompletedAnvil => {
                self.gold += 12;
                c.offer_armory(Kind::Completed);
            }
            Prize::Chest => {
                self.gold += 10;
                items::grant(&mut c.bag, 143);
            }
            Prize::OneOfEach => c.draws.extend((1..=4).map(Draw::Tier)),
            Prize::FiveAndGold => {
                self.gold += 6;
                c.draws.push(Draw::Tier(5));
            }
            // No supported four-star sheet for this five-cost. Do not silently
            // issue a three-star unit or return 27 copies to a nine-copy pool.
            Prize::FourStar => c.pending_rewards.push("four_star:86".into()),
            Prize::ChampionAndItem(k) => {
                c.draws.push(Draw::Ranked(k, 3));
                items::grant(&mut c.bag, 14 + c.hand_rng.below(36) as u16);
            }
            Prize::Partner => {
                c.draws.push(Draw::Ranked(54, 2));
                for id in [56, 88, 140] {
                    items::grant(&mut c.bag, id);
                }
            }
            Prize::Swords => {
                self.gold += 4;
                c.account.free_rolls += 4;
                for _ in 0..4 {
                    items::grant(&mut c.bag, 6);
                }
            }
            Prize::Crown => items::grant(&mut c.bag, 11),
            Prize::Hatchet => {
                items::grant(&mut c.bag, 81);
                items::grant(&mut c.bag, 140);
            }
        }
    }
    pub(super) fn performance_rewards(&mut self) {
        let c = self.career.as_mut().unwrap();
        if self.board.iter().any(|v| v.0 == 31) {
            c.draws.push(Draw::Any)
        }
    }
}
