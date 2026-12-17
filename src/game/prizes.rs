//! Redeem progress on a real player combat, once per owning seat. Never
//! draw another player's units before the stock boundary in distribute().
use super::{seat::Seat, Player, RULES};
use crate::season::{
    economy::Grant,
    payouts::{Prize, Source},
};

pub(super) const CASH_OUT: usize = 525;
pub(super) const KEEP: usize = 526;
pub(super) const FLIP: usize = 527;

impl Seat {
    fn finale(&mut self) {
        for id in self.bag.iter_mut().chain(
            self.board
                .iter_mut()
                .chain(&mut self.bench)
                .chain(self.overflow.iter_mut().map(|(_, h)| h))
                .flat_map(|h| h.items.iter_mut()),
        ) {
            if (14..=49).contains(id) {
                *id += 90;
            }
        }
    }

    fn pay(&mut self, prize: Prize, grant: &mut Grant) {
        if prize.source == Source::Hype && prize.threshold == 3750 {
            self.finale()
        }
        for &gift in &prize.gifts {
            self.gift(0, gift, grant)
        }
        self.prizes.received.push(prize);
    }
}

impl Player {
    pub(super) fn active_remix(&self) -> bool {
        let Some(c) = &self.career else { return false };
        let feature = c.feature(&self.board);
        let mut members = 0u128;
        for (p, h) in self.board.iter().zip(&c.board) {
            if RULES.units[p.0].has(7) || h.group(7) || feature.bits(p.0) & (1 << 7) != 0 {
                members |= 1 << p.0;
            }
        }
        members.count_ones() >= 3
    }

    pub(super) fn trait_prizes(&mut self) {
        let c = self.career.as_mut().unwrap();
        let mut payment = Grant::default();
        let next = c.prizes.cross(
            self.progress.heat_x2 / 2,
            c.quests.totals.score,
            c.ionic_members >= 7,
            &mut c.prize_rng,
        );
        for p in next {
            c.pay(p, &mut payment);
        }
        if c.true_members >= 3 && c.quests.rounds > 0 && c.quests.rounds % 4 == 0 {
            c.prizes.exchange = true;
        }
        self.apply_grant(payment)
    }

    pub(super) fn resolve_bling(&mut self, cash: bool) {
        let c = self.career.as_mut().unwrap();
        if let Some(prize) = c
            .prizes
            .convert(&mut c.quests.bling, cash, &mut c.prize_rng)
        {
            let mut payment = Grant::default();
            c.pay(prize, &mut payment);
            self.apply_grant(payment);
        }
    }
}
