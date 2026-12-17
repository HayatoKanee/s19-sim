//! One round of progress for one seat. Frozen deployment counts are used
//! even if an ally dies, transforms or the reward itself grants more units.
use super::{rewards::Draw, seat::Seat, *};
use crate::season::{armory::Kind, items::grant};

pub(super) const LADDER: [usize; 10] = [2, 3, 4, 5, 6, 7, 8, 9, 13, 14];

impl Seat {
    fn ladder_prize(&mut self, n: usize) -> i32 {
        let mut gold = 0;
        match n {
            2 => {
                gold = 1;
                grant(&mut self.bag, 140);
            }
            3 => gold = 3,
            4 => gold = 5,
            5 => grant(&mut self.bag, 1 + self.rewards.below(8) as u16),
            6 if self.rewards.below(2) == 0 => gold = 7,
            6 => self.draws.extend([Draw::Tier(3); 2]),
            7 => {
                gold = 2;
                self.offer_armory(Kind::Component);
            }
            8 if self.rewards.below(7) < 4 => {
                for _ in 0..2 {
                    grant(&mut self.bag, 1 + self.rewards.below(8) as u16);
                }
            }
            8 => self.offer_armory(Kind::Completed),
            9 => {
                gold = 10;
                self.draws.extend([Draw::Tier(5); 2]);
                grant(&mut self.bag, 143);
            }
            13 => {
                gold = 15;
                for id in [130, 141, 147] {
                    grant(&mut self.bag, id);
                }
            }
            14 => {
                gold = 10;
                grant(&mut self.bag, 148);
            }
            _ => unreachable!(),
        }
        gold
    }

    pub(super) fn round_prizes(&mut self, player_damage: i32, pvp: bool, winners: usize) -> i32 {
        let mut gold = 0;
        let mut ladder = None;
        let mut chest = false;
        for t in &mut self.tracks {
            match t.id {
                105 if pvp => {
                    if let Some(&n) = LADDER.get(usize::from(t.count)) {
                        if self.qualifying_traits >= n {
                            ladder = Some(n);
                            t.count += 1;
                        }
                    }
                }
                249 if winners > 0 => {
                    let chance = (5 + 15 * self.choreographers).min(100);
                    for _ in 0..winners {
                        gold += i32::from(self.rewards.below(100) < chance);
                    }
                }
                318 if player_damage > 0 && t.count < 80 => {
                    t.count = (i32::from(t.count) + player_damage).min(80) as u16;
                    chest = t.count == 80;
                }
                _ => (),
            }
        }
        if let Some(n) = ladder {
            gold += self.ladder_prize(n);
        }
        if chest {
            self.draws.push(Draw::Pair(4));
            self.draws.extend([Draw::Tier(5); 3]);
            for _ in 0..2 {
                self.offer_armory(Kind::Completed);
            }
        }
        gold
    }
}

impl Player {
    pub(super) fn challenge_rewards(
        &mut self,
        res: &crate::combat::ResultData,
        offset: usize,
        right: bool,
        pvp: bool,
        ghost: bool,
    ) {
        let c = self.career.as_mut().unwrap();
        let signed = if right { -res.signed } else { res.signed };
        let winners = if signed > 0 && c.account.cards().contains(&249) {
            res.summary[offset..offset + self.board.len()]
                .iter()
                .filter(|v| v.0 > 0)
                .count()
        } else {
            0
        };
        let damage = if pvp && !ghost { signed.max(0) } else { 0 };
        self.gold += c.round_prizes(damage, pvp, winners);
        if let Some(timer) = c.tracks.iter_mut().find(|t| t.id == 217) {
            if let Some(index) = self.board.iter().position(|p| p.2 == 27) {
                let total = timer.count + res.contributions[offset + index].1 as u16;
                self.gold += i32::from(total / 5);
                timer.count = total % 5;
            }
        }
    }
}
