//! Predicates from the 19.1C archive. Evaluate once when an offer is
//! generated. An individual reroll draws from the same eligible pool.
#[cfg(test)]
mod tests;

use super::catalog::{Card, Tier};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shift {
    Raise,
    Lower,
}

impl Shift {
    pub(crate) fn apply(self, tier: Tier) -> Option<Tier> {
        use Tier::*;
        match (self, tier) {
            (Self::Raise, Silver) | (Self::Lower, Prismatic) => Some(Gold),
            (Self::Raise, Gold) => Some(Prismatic),
            (Self::Lower, Gold) => Some(Silver),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Requirement {
    Active {
        group: usize,
        minimum: [usize; 3],
        #[serde(default)]
        hp: i32,
    },
    Below(usize, usize),
    Health(i32),
    Gold(i32),
    Copies(i32),
    Bare(usize),
    MeleeGear([usize; 3]),
    Gated([usize; 3]),
    Shared(usize),
    Next(Shift),
    Managers,
}

#[derive(Default)]
pub(crate) struct Position {
    pub sampling_tables: bool,
    pub groups: [usize; 27],
    pub kda_stars: usize,
    pub health: i32,
    pub gold: i32,
    pub same: i32,
    pub bare: usize,
    pub melee_gear: usize,
    pub gated: usize,
    pub shared: usize,
    pub managers: bool,
    pub next_tier: Option<Tier>,
}

impl Requirement {
    pub(crate) fn met(self, stage: usize, s: &Position) -> bool {
        if !(2..=4).contains(&stage) {
            return false;
        }
        let take = |a: [usize; 3]| a[stage - 2];
        match self {
            Self::Active { group, minimum, hp } => {
                let n = if group == 10 {
                    s.kda_stars
                } else {
                    s.groups[group]
                };
                n >= take(minimum) && s.health >= hp
            }
            Self::Below(group, n) => s.groups[group] < n,
            Self::Health(n) => s.health >= n,
            Self::Gold(n) => s.gold >= n,
            Self::Copies(n) => s.same >= n,
            Self::Bare(n) => s.bare >= n,
            Self::MeleeGear(minimum) => s.melee_gear >= take(minimum),
            Self::Gated(minimum) => s.gated >= take(minimum),
            Self::Shared(n) => s.shared >= n,
            Self::Next(change) => s.next_tier.and_then(|t| change.apply(t)).is_some(),
            Self::Managers => s.managers,
        }
    }
}

impl Card {
    pub(crate) fn shift(&self) -> Option<Shift> {
        match self.requirement {
            Some(Requirement::Next(shift)) => Some(shift),
            _ => None,
        }
    }
    pub(crate) fn grants_tier(&self) -> Option<Tier> {
        match self.id {
            4..=6 => Some(Tier::Silver),
            95 | 96 | 163..=165 | 178 => Some(Tier::Gold),
            144 | 145 | 166 | 167 => Some(Tier::Prismatic),
            _ => None,
        }
    }
    pub(crate) fn can_offer(
        &self,
        stage: usize,
        owned: &[u16],
        encounter: Option<u16>,
        state: Option<&Position>,
    ) -> bool {
        // A missing recorded outcome stays pending outside table sampling.
        if (self.id == 97 && !state.is_some_and(|s| s.sampling_tables))
            || !super::encounters::allows(encounter, self.id)
            || !self.eligible(stage, owned, true)
        {
            return false;
        }
        if self.conditional
            && !self
                .requirement
                .zip(state)
                .is_some_and(|(r, s)| r.met(stage, s))
        {
            return false;
        }
        self.grant
            .is_none_or(|g| g.gold >= 0 || state.is_some_and(|s| s.gold >= -g.gold))
            && (self.combat.is_some()
                || self.grant.is_some()
                || self.hook.is_some()
                || !self.schedule.is_empty()
                || self.event())
    }
}
