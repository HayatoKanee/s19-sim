//! Stateful economy effects. Keep one progress record per selection and
//! separate random draws for awards from shop and combat RNG.
use super::{rewards::Draw, seat::Seat, *};
use crate::season::{
    armory::recommended,
    catalog::Tier,
    items::{self, ITEMS},
    quests::Counters,
    schedule::Track,
};

fn choices(cost: i32, keep: impl Fn(usize) -> bool) -> Vec<usize> {
    RULES
        .units
        .iter()
        .filter(|s| !s.gated && s.cost == cost && keep(s.key))
        .map(|s| s.key)
        .collect()
}
fn emblem(group: usize) -> Option<u16> {
    ITEMS
        .iter()
        .find(|t| t.gear.and_then(|g| g.group()) == Some(group))
        .map(|t| t.id)
}
fn repeat(draws: &mut Vec<Draw>, k: usize, n: usize) {
    draws.extend(std::iter::repeat_n(Draw::Specific(k), n))
}
impl Seat {
    fn blueprint(&mut self, id: u16) -> usize {
        // Class order here is the last listed class in the 19.1C table.
        // Exclude classes that don't have a corresponding emblem.
        let choices: &[(usize, usize)] = match id {
            40 => &[
                (1, 2),
                (2, 4),
                (2, 5),
                (3, 6),
                (3, 5),
                (7, 10),
                (7, 12),
                (11, 13),
                (12, 0),
                (12, 16),
                (13, 9),
                (13, 17),
                (13, 16),
                (14, 15),
                (14, 17),
            ],
            87 => &[(34, 16), (36, 5), (43, 12), (44, 21), (46, 22), (48, 5)],
            189 => &[(0, 1), (4, 8), (6, 8), (8, 14), (9, 1), (10, 14)],
            _ => unreachable!(),
        };
        let (k, g) = choices[self.rewards.below(choices.len())];
        self.draws.push(if id == 87 {
            Draw::Specific(k)
        } else {
            Draw::Ranked(k, 2)
        });
        items::grant(&mut self.bag, emblem(g).unwrap());
        k
    }

    fn reunion(&mut self, mut price: i32) {
        // A one-cost fallback keeps the requested total attainable.
        let mut groups: Vec<_> = (0..27)
            .filter(|&g| !choices(1, |k| RULES.units[k].has(g)).is_empty())
            .collect();
        self.rewards.shuffle(&mut groups);
        let group = groups[0];
        let mut used = [0; 94];
        while price > 0 {
            let pool: Vec<_> = RULES
                .units
                .iter()
                .filter(|s| s.has(group) && !s.gated && s.cost <= price && used[s.key] < s.supply)
                .collect();
            if pool.is_empty() {
                self.pending_rewards
                    .push(format!("reunion:{group}:{price}"));
                break;
            }
            let s = pool[self.rewards.below(pool.len())];
            self.draws.push(Draw::Specific(s.key));
            price -= s.cost;
            used[s.key] += 1;
        }
    }
    pub(super) fn series_pick(&mut self, id: u16) {
        let mut timer = Track::selected(id);
        match id {
            40 | 87 | 189 => timer.key = Some(self.blueprint(id)),
            116 => timer.remaining = 11,
            120 => self.syndicate = true,
            199 => {
                self.draws.push(Draw::Tier(1));
                timer.count = 1;
            }
            300 | 321 | 322 => {
                let pool = choices(if id == 321 { 1 } else { 2 }, |_| true);
                let k = pool[self.rewards.below(pool.len())];
                timer.key = Some(k);
                repeat(&mut self.draws, k, if id == 322 { 2 } else { 1 });
            }
            326 | 327 => self.reunion(if id == 326 { 10 } else { 16 }),
            323 => timer.remaining = 2,
            53 | 237 => timer.remaining = 1,
            68 | 69 | 191 => self.next_shift = crate::season::catalog::card(id).unwrap().shift(),
            _ => (),
        }
        self.tracks.push(timer);
    }
    pub(super) fn tier_bonus(&mut self, tier: Option<Tier>) -> Option<Tier> {
        match self.next_shift.take() {
            Some(change) => tier.and_then(|t| change.apply(t)),
            None => tier,
        }
    }
    pub(super) fn series_level(&mut self) {
        for t in &self.tracks {
            if let (300, Some(k)) = (t.id, t.key) {
                self.draws.push(Draw::Specific(k))
            }
        }
    }
    pub(super) fn promoted(&mut self, k: usize, stars: usize) {
        if stars == 3 {
            self.three_stars += 1;
            if self.account.cards().contains(&85) {
                repeat(&mut self.draws, k, 3)
            }
            for t in &mut self.tracks {
                if t.id == 45 && *t.key.get_or_insert(k) == k {
                    t.count += 1
                }
            }
        }
        if stars == 2 && self.account.cards().contains(&126) && RULES.units[k].has(10) {
            let mut cost = RULES.units[k].cost;
            if cost > 1 && self.rewards.below(2) == 1 {
                cost -= 1
            }
            let pool = choices(cost, |v| RULES.units[v].has(10));
            if !pool.is_empty() {
                self.draws
                    .push(Draw::Specific(pool[self.rewards.below(pool.len())]));
            }
        }
    }
    pub(super) fn purchased(&mut self, k: usize) {
        for t in &mut self.tracks {
            if t.remaining == 0 {
                continue;
            }
            if matches!(t.id, 53 | 237) && RULES.units[k].cost == 1 {
                t.remaining = 0;
                repeat(&mut self.draws, k, 8);
            }
            if t.id == 323 && RULES.units[k].cost == 5 && RULES.units[k].gated && t.key != Some(k) {
                let pool = recommended(k);
                items::grant(&mut self.bag, pool[self.rewards.below(pool.len())]);
                t.remaining -= 1;
                t.key = Some(k);
            }
        }
    }
    pub(super) fn series_round(&mut self, stage: usize, n: usize) {
        for t in &mut self.tracks {
            match t.id {
                40 if (stage, n) == (3, 1) => repeat(&mut self.draws, t.key.unwrap(), 6),
                45 if t.key.is_some() => repeat(&mut self.draws, t.key.unwrap(), t.count as usize),
                160 if n == 1 => items::grant(&mut self.bag, 50 + self.rewards.below(22) as u16),
                199 if t.count < 9 && (n == 1 || n == 5) => {
                    let cost = (stage as i32 - 1).clamp(1, 5);
                    self.draws.push(Draw::Tier(cost));
                    t.count += 1;
                    if cost == 5 {
                        t.count = 9
                    }
                }
                206 if n == 1 && t.count < 2 => {
                    t.count += 1;
                    self.draws.push(Draw::Tier(5));
                    self.draws.push(Draw::Pair(1))
                }
                321 | 322 => self.draws.push(Draw::Specific(t.key.unwrap())),
                _ => (),
            }
        }
        if self
            .account
            .cards()
            .iter()
            .any(|id| matches!(id, 179..=183))
        {
            for k in &mut self.bag {
                let group = match *k {
                    1..=8 => (1, 8),
                    14..=49 => (14, 36),
                    50..=71 => (50, 22),
                    72..=103 => (72, 32),
                    104..=139 => (104, 36),
                    _ => continue,
                };
                *k = group.0 + self.rewards.below(group.1) as u16;
            }
        }
    }
    pub(super) fn series_battle(
        &mut self,
        board: &[Piece],
        pvp: Option<bool>,
        delta: Counters,
        pay: &mut crate::season::economy::Grant,
    ) {
        use crate::season::cloning::{self, Reward};
        for t in &mut self.tracks {
            match t.id {
                133 if pvp.is_some() => match cloning::draw(board, &mut self.rewards) {
                    Reward::Gold(n) => pay.gold += n,
                    Reward::Copy(k) => self.draws.push(Draw::Specific(k)),
                },
                243 if pvp.is_some() => {
                    if let Some(k) = delta.first_victim {
                        self.draws.push(Draw::Specific(k));
                        let prev = t.count;
                        t.count += RULES.units[k].cost as u16;
                        if prev < 21 && t.count >= 21 {
                            items::grant(&mut self.bag, 40)
                        }
                    }
                }
                _ => (),
            }
        }
    }
}

impl Game {
    pub(super) fn syndicate_match(&mut self, i: usize, j: usize) {
        if !self.players[i].career.as_ref().unwrap().syndicate
            && !self.players[j].career.as_ref().unwrap().syndicate
        {
            return;
        }
        let [a, b] = self.players.get_disjoint_mut([i, j]).unwrap();
        let (owner, target) = if a.career.as_ref().unwrap().syndicate {
            (a, b)
        } else {
            (b, a)
        };
        let target_state = target.career.as_mut().unwrap();
        if !target_state.syndicate {
            let paid = target.gold.min(3);
            target.gold -= paid;
            owner.gold += paid;
            target_state.syndicate = true
        }
    }
}
