//! Planning-round economy. The caller settles combat gold before entering
//! the next round. Draft and stage-one transitions have separate payouts.
use super::catalog::card;
use crate::rng::Random;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Hook {
    LevelEight,
    Royalties,
    FirstPick,
    CalculatedLoss,
    ShoppingSpree,
    LevelNineRolls,
    HedgeFund,
    FutureFocused,
    Rhythm,
    Scaling,
    LateSpecialist,
    Hustler,
    CalledShot,
    Crafted,
    HardBargain,
    Ticket,
    QuickStreaks,
    CommerceCore,
    Patient,
    Ambitious,
    Luxury,
    LevelUp,
    Birthday,
    Kingslayer,
    Lucky,
    LuckyPlus,
    HeatRolls,
    Greed,
    Invested,
    Investment,
    InvestmentIi,
    EmptyBag,
    Era,
    EraPlus,
    MoneyTree,
    TwoOut,
    Gains,
    GainsIi,
    Sector,
}
use Hook::*;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Grant {
    pub gold: i32,
    pub xp: i32,
    pub rolls: i32,
    pub health: i32,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Income {
    pub base: i32,
    pub interest: i32,
    pub streak: i32,
    pub refund: i32,
    pub bonus: Grant,
}
impl Income {
    pub fn payment(self) -> Grant {
        Grant {
            gold: self.base + self.interest + self.streak + self.refund + self.bonus.gold,
            ..self.bonus
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Account {
    owned: Vec<u16>,
    bonus: Option<u16>,
    pub total_interest: i32,
    pub pvp_rounds: u16,
    bank: i32,
    pub free_rolls: i32,
    pub bought: bool,
    future: Option<u8>,
    packages: u8,
    paid_out: bool,
}

impl Account {
    pub fn cards(&self) -> &[u16] {
        &self.owned
    }
    pub fn has(&self, hook: Hook) -> bool {
        self.owned
            .iter()
            .any(|&id| card(id).is_ok_and(|c| c.hook == Some(hook)))
    }
    pub fn pick(
        &mut self,
        id: u16,
        stage: usize,
        gold: i32,
        heat: i32,
        rng: &mut Random,
    ) -> Result<Grant, &'static str> {
        let c = card(id)?;
        if self.owned.len() >= 3 + usize::from(self.bonus.is_some())
            || !c.eligible(stage, &self.owned, true)
        {
            return Err("duplicate, excluded or out-of-stage augment");
        }
        let mut g = c.grant.unwrap_or_default();
        if gold + g.gold < 0 {
            return Err("insufficient gold for selection");
        }
        match c.hook {
            Some(FutureFocused) => self.future = Some(5),
            Some(Luxury) => self.packages = 2,
            Some(Lucky | LuckyPlus) if rng.below(2) == 1 => {
                g.gold += if c.hook == Some(Lucky) { 4 } else { 6 }
            }
            Some(HeatRolls) => g.rolls += 2 + heat / 250,
            _ => (),
        }
        self.owned.push(id);
        Ok(g)
    }
    pub(crate) fn pick_bonus(
        &mut self,
        id: u16,
        gold: i32,
        heat: i32,
        rng: &mut Random,
    ) -> Result<Grant, &'static str> {
        let source = card(*self.owned.last().ok_or("no bonus card source")?)?;
        let bonus = card(id)?;
        if self.bonus.is_some()
            || source.grants_tier() != Some(bonus.tier)
            || bonus.grants_tier().is_some()
        {
            return Err("unexpected bonus card");
        }
        self.bonus = Some(id);
        let result = self.pick(id, source.stages[0], gold, heat, rng);
        if result.is_err() {
            self.bonus = None;
        }
        result
    }
    pub fn cap(&self) -> i32 {
        if self.has(Hustler) {
            0
        } else if self.has(HedgeFund) {
            10
        } else if self.has(InvestmentIi) {
            7
        } else {
            5
        }
    }
    pub fn xp_purchase(&self) -> (i32, i32) {
        (
            4 - i32::from(self.has(Ambitious)),
            4 + 2 * i32::from(self.has(LevelUp)),
        )
    }
    pub fn level_reward(&self, level: usize) -> Grant {
        let mut g = Grant::default();
        if level == 8 && self.has(LevelEight) {
            g.rolls += 20;
        }
        if level == 9 {
            if self.has(LateSpecialist) {
                g.gold += 27;
            }
            if self.has(LevelNineRolls) {
                g.rolls += 3;
            }
        }
        if self.has(ShoppingSpree) {
            g.rolls += level as i32 + 1;
        }
        if self.has(Ambitious) {
            g.rolls += 2;
            g.health += 2;
        }
        if self.has(Birthday) {
            g.gold += 1;
        }
        g
    }
    pub fn next_streak(&self, previous: i32, won: bool) -> i32 {
        let n = 1 + i32::from(self.has(QuickStreaks));
        if won {
            previous.max(0) + n
        } else {
            previous.min(0) - n
        }
    }
    pub fn enter(
        &mut self,
        (stage, n): (usize, usize),
        gold: i32,
        streak: i32,
        heat: i32,
    ) -> Income {
        if stage == 1 || n == 4 {
            return Income::default();
        }
        let mut inc = Income {
            base: if (stage, n) == (2, 2) { 4 } else { 5 },
            interest: (gold.max(0) / 10).min(self.cap()),
            streak: match streak.unsigned_abs() {
                0..=1 => 0,
                2..=4 => 1,
                5 => 2,
                _ => 3,
            },
            ..Default::default()
        };
        self.total_interest += inc.interest;
        // Include the income credited on entry to 3-3. Exact intra-round
        // ordering and fractional refunds are assumptions for this profile.
        if (stage, n) <= (3, 3) && (self.has(Gains) || self.has(GainsIi)) {
            self.bank += inc.interest;
            if (stage, n) == (3, 3) {
                inc.refund = self.bank * if self.has(GainsIi) { 125 } else { 100 } / 100;
                self.bank = 0;
            }
        }
        let g = &mut inc.bonus;
        g.xp = 2;
        if self.has(MoneyTree) {
            g.gold += 7;
        }
        if self.has(Royalties) {
            g.gold += 2;
        }
        if self.has(Sector) {
            g.rolls += 1;
        }
        if self.has(CommerceCore) {
            g.rolls += 3;
        }
        if self.has(Patient) && !self.bought {
            g.rolls += 1;
        }
        if self.has(Invested) {
            g.rolls += (gold / 10 - 5).clamp(0, 3);
        }
        if n == 1 {
            if self.has(Greed) {
                g.gold += 7;
            }
            if self.packages > 0 {
                self.packages -= 1;
                g.gold += 5;
            }
            if self.has(Era) || self.has(EraPlus) {
                g.xp += if self.has(EraPlus) { 8 } else { 4 };
                g.rolls += 2;
            }
            if self.has(HeatRolls) {
                g.rolls += 2 + heat / 250;
            }
        }
        if n != 7 {
            if self.has(Hustler) {
                g.gold += 3;
            }
            if self.has(Scaling) {
                g.xp += 2;
            }
        }
        self.bought = false;
        inc
    }
    pub fn after_pvp(&mut self, won: bool, behind: bool, empty_bag: bool) -> Grant {
        self.pvp_rounds += 1;
        let mut g = Grant {
            gold: i32::from(won),
            ..Default::default()
        };
        if won {
            if self.has(Rhythm) {
                g.rolls += 1;
            }
            if self.has(Kingslayer) {
                g.gold += if behind { 6 } else { 1 };
            }
        } else if self.has(CalculatedLoss) {
            g.gold += 2;
            g.rolls += 1;
        }
        if empty_bag && self.has(EmptyBag) {
            g.xp += 2;
        }
        if let Some(n) = &mut self.future {
            *n -= 1;
            if *n == 0 {
                g.gold += 5;
                self.future = None;
            }
        }
        g
    }
    pub fn eliminations(&mut self, n: usize) -> i32 {
        if !self.paid_out && n >= 2 && self.has(TwoOut) {
            self.paid_out = true;
            40
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn account(id: u16) -> Account {
        let mut a = Account::default();
        a.pick(
            id,
            card(id).unwrap().stages[0],
            100,
            0,
            &mut Random::seed(&[1]),
        )
        .unwrap();
        a
    }
    #[test]
    fn wallet_readings_first_thirteen_and_six_rechecks() {
        // Balance after the fight, before the next planning phase.
        let mut a = Account::default();
        for (s, n, cash, streak, expected) in [
            (2, 2, 0, -1, 4),
            (2, 2, 1, 1, 4),
            (2, 3, 1, -2, 6),
            (2, 3, 4, 2, 6),
            (2, 3, 5, 1, 5),
            (2, 6, 20, 1, 7),
            (2, 7, 34, 2, 9),
            (3, 3, 51, 1, 10),
            (2, 6, 10, 4, 7),
            (2, 7, 21, 5, 9),
            (3, 3, 56, 7, 13),
            (3, 5, 64, 8, 13),
            (3, 7, 58, 10, 13),
            (2, 2, 3, 1, 4),
            (2, 3, 12, 2, 7),
            (2, 2, 0, 1, 4),
            (2, 3, 1, 2, 6),
            (2, 2, 1, 1, 4),
            (2, 3, 2, 2, 6),
        ] {
            assert_eq!(a.enter((s, n), cash, streak, 0).payment().gold, expected);
        }
    }
    #[test]
    fn interest_rounding_caps_and_refunds() {
        for (id, max) in [(54, 10), (90, 0), (240, 5), (241, 7)] {
            let mut a = account(id);
            assert_eq!(a.enter((2, 4), 121, 5, 0).payment(), Grant::default());
            assert_eq!(a.enter((2, 5), 121, 5, 0).interest, max);
            assert_eq!(a.total_interest, max);
        }
        let mut a = account(335);
        assert_eq!(a.enter((2, 3), 39, 0, 0).interest, 3);
        let reward = a.enter((3, 3), 17, 0, 0);
        assert_eq!((reward.interest, reward.refund), (1, 5));
        assert_eq!(a.enter((3, 5), 18, 0, 0).refund, 0);
        assert_eq!(account(90).enter((2, 7), 100, 0, 0).payment().gold, 5);
        assert_eq!(account(90).enter((2, 5), 100, 0, 0).payment().gold, 8);
    }
    #[test]
    fn event_grants_and_streak_reversal() {
        let a = account(158);
        assert_eq!(a.next_streak(4, false), -2);
        assert_eq!(a.next_streak(-2, false), -4);
        assert_eq!(a.next_streak(-4, true), 2);
        assert_eq!(account(205).xp_purchase(), (3, 4));
        assert_eq!(account(209).xp_purchase(), (4, 6));
        assert_eq!(account(39).level_reward(8).rolls, 9);
        let mut a = account(71);
        for turn in 1..=7 {
            assert_eq!(
                a.after_pvp(false, false, false).gold,
                if turn == 5 { 5 } else { 0 }
            );
        }
        let mut a = account(278);
        assert_eq!(
            [a.eliminations(1), a.eliminations(3), a.eliminations(4)],
            [0, 40, 0]
        );
    }
}
