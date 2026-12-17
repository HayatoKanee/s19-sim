//! Optional planning choices. Draws use the seat's own stream, and only the
//! first pending choice is public. Pools are explicit simulations, not
//! observations of the server's recommendation or item weighting model.
use crate::{
    rng::Random,
    rules::{Role, RULES},
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Component,
    Completed,
    Artifact,
    Emblem,
    Radiant,
    Scroll,
    Nested,
    FollowUp,
    Echo,
    Cash,
    Tailored(usize, bool),
}

#[derive(Default, Serialize)]
pub struct Armory {
    pub kind: Option<Kind>,
    pub choices: Vec<u16>,
    #[serde(skip)]
    next: VecDeque<Kind>,
}
pub fn recommended(key: usize) -> &'static [u16] {
    let stats = &RULES.units[key];
    match stats.role {
        Role::Tank => &[16, 17, 21, 23, 26, 28, 36, 38, 39, 45],
        Role::Marksman if stats.physical => &[15, 20, 22, 25, 27, 30, 34, 41, 49],
        Role::Assassin | Role::Fighter if stats.physical => &[17, 18, 24, 25, 29, 31, 32, 48],
        Role::Assassin | Role::Fighter => &[14, 18, 29, 32, 33, 35, 37, 39],
        _ if stats.physical => &[15, 20, 25, 27, 29, 30, 34, 41],
        _ => &[19, 27, 33, 35, 37, 42, 43, 44, 46],
    }
}

impl Armory {
    pub fn offer(&mut self, kind: Kind, rng: &mut Random) {
        if self.kind.is_some() {
            self.next.push_back(kind);
            return;
        }
        self.kind = Some(kind);
        self.choices = match kind {
            Kind::Cash => vec![76, 82, 96],
            Kind::Component | Kind::Echo | Kind::FollowUp => (1..=8).collect(),
            Kind::Completed => (14..=49).collect(),
            Kind::Emblem => (50..=71).collect(),
            Kind::Artifact | Kind::Nested => (72..=103).collect(),
            Kind::Radiant => (104..=139).collect(),
            Kind::Scroll => vec![167, 168],
            Kind::Tailored(k, radiant) => recommended(k)
                .iter()
                .map(|&i| i + 90 * u16::from(radiant))
                .collect(),
        };
        if kind != Kind::Scroll {
            rng.shuffle(&mut self.choices)
        }
        self.choices.truncate(match kind {
            Kind::Radiant => 5,
            Kind::Tailored(..) | Kind::Echo => 3,
            _ => 4,
        });
    }
    pub fn pick(&mut self, idx: usize, rng: &mut Random) -> Option<u16> {
        let item = *self.choices.get(idx)?;
        self.kind = None;
        self.choices.clear();
        if let Some(kind) = self.next.pop_front() {
            self.offer(kind, rng)
        }
        Some(item)
    }
}
