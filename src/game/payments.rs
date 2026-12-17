//! Commit rewards in one place. Unit requests are intentionally queued until
//! a safe stock boundary, so they cannot change a pending opponent snapshot.
use super::{rewards::Draw, seat::Seat, *};
use crate::season::{
    armory::Kind,
    catalog::card,
    economy::Grant,
    items::{grant, Category, ITEMS},
    quests::Counters,
    schedule::{Clock, Gift},
};

impl Seat {
    pub(super) fn gift(&mut self, id: u16, gift: Gift, payment: &mut Grant) {
        use Gift::*;
        let item = match gift {
            Item(k) => k,
            TwoStar(k) => {
                self.draws.push(Draw::Ranked(k, 2));
                return;
            }
            Unit(k) => {
                self.draws.push(Draw::Specific(k));
                return;
            }
            Cost(n) => {
                self.draws.push(if id == 231 {
                    Draw::Fourcing
                } else {
                    Draw::Tier(n)
                });
                return;
            }
            DifferentUnits(cost, count) => {
                self.draws.push(Draw::distinct(cost, count));
                return;
            }
            Triple(n) => {
                self.draws.push(Draw::Triple(n));
                return;
            }
            Pair(n) => {
                self.draws.push(Draw::Pair(n));
                return;
            }
            Member(g) => {
                self.draws.push(Draw::Group(g));
                return;
            }
            Armory(kind) => {
                self.offer_armory(kind);
                return;
            }
            Gold(g) => {
                payment.gold += g;
                return;
            }
            Xp(g) => {
                payment.xp += g;
                return;
            }
            Component => 1 + self.rewards.below(8) as u16,
            Complete => 14 + self.rewards.below(36) as u16,
            Emblem => 50 + self.rewards.below(22) as u16,
            Radiant => 104 + self.rewards.below(36) as u16,
            Artifact => 72 + self.rewards.below(32) as u16,
            Boost => 155 + self.rewards.below(6) as u16,
            DupeComponents => {
                let k = 1 + self.rewards.below(8) as u16;
                grant(&mut self.bag, k);
                k
            }
            Distinct => {
                let pool = (1..=8)
                    .filter(|n| self.components & (1 << n) == 0)
                    .collect::<Vec<u16>>();
                if pool.is_empty() {
                    return;
                }
                let k = pool[self.rewards.below(pool.len())];
                self.components |= 1 << k;
                k
            }
            Craft(part) => {
                let pool: Vec<_> = ITEMS
                    .iter()
                    .filter(|v| v.kind == Category::Completed && v.recipe.unwrap().contains(&part))
                    .collect();
                pool[self.rewards.below(pool.len())].id
            }
            Pack => {
                let (mut remaining, guaranteed) =
                    [(12, 3), (18, 4), (26, 5)][usize::from(id - 136)];
                self.draws.push(Draw::Tier(guaranteed));
                remaining -= guaranteed;
                while remaining > 0 {
                    let n = 1 + self.rewards.below(remaining.min(guaranteed) as usize) as i32;
                    self.draws.push(if id == 231 {
                        Draw::Fourcing
                    } else {
                        Draw::Tier(n)
                    });
                    remaining -= n;
                }
                return;
            }
            Coin => {
                if self.rewards.below(2) == 0 {
                    144
                } else {
                    self.offer_armory(Kind::Completed);
                    self.offer_armory(Kind::Completed);
                    return;
                }
            }
            Mushrooms => {
                let mut large = 0;
                for _ in 0..if id == 169 { 6 } else { 11 } {
                    let n = if large < 2 && self.rewards.below(100) < 5 {
                        large += 1;
                        2
                    } else {
                        1
                    };
                    match self.rewards.below(3) {
                        0 => payment.rolls += n,
                        1 => payment.xp += 2 * n,
                        _ => payment.health += 3 * n,
                    }
                }
                return;
            }
            TankItem => {
                let pool = crate::season::armory::recommended(33);
                pool[self.rewards.below(pool.len())]
            }
        };
        if id == 227 && gift == Gift::Emblem {
            self.shared_trait = crate::season::items::item(item)
                .and_then(|v| v.gear)
                .and_then(|g| g.group())
                .map(|g| g as u8);
            debug_assert!(self.shared_trait.is_some());
        }
        grant(&mut self.bag, item);
    }
    pub(super) fn pick_armory(&mut self, k: usize) -> i32 {
        let kind = self.armory.kind.unwrap();
        let item = self.armory.pick(k, &mut self.rewards).unwrap();
        grant(&mut self.bag, item);
        match kind {
            Kind::Nested => self.offer_armory(Kind::FollowUp),
            Kind::FollowUp => {
                return if self.account.cards().contains(&52) {
                    8
                } else {
                    6
                }
            }
            Kind::Echo => self.echo = Some((item, 2)),
            _ => (),
        }
        0
    }
}
impl Player {
    pub(super) fn code_step(&mut self, action: usize, before: usize) {
        let Some(c) = self.career.as_mut().filter(|c| c.code.card > 0) else {
            return;
        };
        let rewards = c.code.enter(action, before, self.level);
        if !rewards.is_empty() {
            let mut pay = Grant::default();
            for &v in rewards {
                c.gift(c.code.card, v, &mut pay);
            }
            self.apply_grant(pay);
        }
    }
    pub(super) fn gift_pick(&mut self, id: u16) {
        if id == 117 {
            self.free_excess_mail();
        }
        let c = self.career.as_mut().unwrap();
        c.series_pick(id);
        if (146..=154).contains(&id) {
            let sequence = (id == 152).then(|| {
                c.plan
                    .tour_sequence
                    .unwrap_or_else(|| 1 + c.rewards.below(5) as u8)
            });
            c.tours.accept(id, sequence, c.plan.signature_cell);
        }
        if matches!(id, 340..=342) {
            c.code.begin(c.stage, id, 0, self.level);
        }
        if id == 49 {
            c.solo_left = 5;
            // Keep the strongest single-slot holder. Any displaced piece
            // retains its gear and remains charged to the stock ledger.
            let keep = (0..self.board.len())
                .filter(|&i| self.board[i].0 != 90)
                .max_by_key(|&i| {
                    let p = &self.board[i];
                    (p.1, c.board[i].items.len(), RULES.units[p.0].cost, -p.2)
                });
            for i in (0..self.board.len()).rev() {
                if Some(i) == keep {
                    continue;
                }
                let mut piece = self.board.remove(i);
                piece.2 = -1;
                let mut holder = c.board.remove(i);
                if holder.boosts.contract {
                    holder.boosts.contract = false;
                    grant(&mut c.bag, 149)
                }
                if self.bench.len() < 9 {
                    self.bench.push(piece);
                    c.bench.push(holder);
                } else {
                    c.overflow.push((piece, holder));
                }
            }
        }
        let mut pay = Grant::default();
        c.windfall_pick(id, &mut pay);
        let active = card(id).unwrap();
        let known = active.event()
            || active.hook.is_some()
            || active.grant.is_some()
            || active.combat.is_some()
            || !active.schedule.is_empty();
        for event in &active.schedule {
            if event.at == Clock::Now {
                for &gift in &event.gifts {
                    c.gift(id, gift, &mut pay)
                }
            }
        }
        if id == 125 {
            self.unlock(47)
        }
        if !known {
            self.career
                .as_mut()
                .unwrap()
                .pending_rewards
                .push(format!("unresolved_card:{id}"));
        }
        self.apply_grant(pay);
    }
    pub(super) fn gift_level(&mut self) {
        let c = self.career.as_mut().unwrap();
        let mut pay = Grant::default();
        c.series_level();
        for id in c.account.cards().to_vec() {
            if id == 211 {
                c.draws
                    .push(Draw::Pair((self.level as i32 - 4).clamp(1, 5)))
            }
            for event in &card(id).unwrap().schedule {
                if event.at == Clock::Level(self.level) {
                    for &gift in &event.gifts {
                        c.gift(id, gift, &mut pay)
                    }
                }
            }
        }
        self.apply_grant(pay);
    }
    pub(super) fn gift_battle(&mut self, delta: Counters, pvp: Option<bool>, dead: u32) {
        let c = self.career.as_mut().unwrap();

        let mut due = Vec::new();
        let mut hatches = false;
        let mut pay = Grant::default();
        c.series_battle(&self.board, pvp, delta, &mut pay);
        c.hatch_roll_egg(&mut pay);
        pay.gold += delta.pinata_gold;
        pay.gold += delta.spotlight_gold;
        if let Some(id) = c
            .account
            .cards()
            .iter()
            .copied()
            .find(|&id| matches!(id, 212 | 213))
        {
            let threshold = if id == 212 { 35 } else { 25 };
            let before = c.management_gold;
            c.management_gold += delta.spotlight_gold;
            if before < threshold && c.management_gold >= threshold {
                c.gift(id, Gift::Unit(74), &mut pay);
                c.gift(id, Gift::Item(36), &mut pay);
            }
        }
        if c.solo_left > 0 {
            c.solo_left -= 1;
            pay.xp += delta.solo_kills;
            if c.solo_left == 0 {
                for _ in 0..2 {
                    c.gift(49, Gift::Component, &mut pay);
                }
            }
        }
        for timer in &mut c.tracks {
            timer.battle(delta, pvp, self.hp, &mut due);
            match timer.id {
                97 | 116 if timer.remaining > 0 => {
                    timer.remaining = timer
                        .remaining
                        .saturating_sub(1 + u16::from(pvp == Some(true)));
                    hatches |= timer.remaining == 0;
                }
                64 if pvp.is_some() && self.bench.len() == 9 => pay.xp += 3,
                173 if pvp.is_some() => pay.xp += if pvp == Some(true) { 2 } else { 3 },
                197 if pvp.is_some() && self.bench.is_empty() => pay.xp += 3,
                301 => {
                    for _ in 0..dead {
                        pay.gold += i32::from(c.rewards.below(100) < 45)
                    }
                }
                _ => (),
            }
        }
        if hatches {
            c.open_golden_egg(&mut pay);
        }
        if let Some((k, left)) = c.echo {
            grant(&mut c.bag, k);
            c.echo = (left > 1).then_some((k, left - 1));
        }
        for (id, g) in due {
            c.gift(id, g, &mut pay)
        }
        self.apply_grant(pay);
        if self
            .career
            .as_ref()
            .is_some_and(|c| c.selectors.losses >= 2)
        {
            self.hp = self.hp.min(0);
        }
    }
}
