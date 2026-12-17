//! Numeric catalog indices are the stable 19.1C audit order. Source keys
//! must retain their case: different records sometimes only differ by case.
use super::economy::{Grant, Hook};
use crate::combat::Augment;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Silver,
    Gold,
    Prismatic,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Card {
    pub id: u16,
    pub key: String,
    pub tier: Tier,
    pub stages: Vec<usize>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub conditional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requirement: Option<super::requirements::Requirement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excludes: Vec<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat: Option<Augment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook: Option<Hook>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grant: Option<Grant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schedule: Vec<super::schedule::Delivery>,
}
pub static CARDS: LazyLock<Vec<Card>> = LazyLock::new(|| {
    let t: Vec<Card> =
        serde_json::from_str(include_str!("catalog.data")).expect("19.1C card catalog");
    assert_eq!(t.len(), 350);
    for (i, c) in t.iter().enumerate() {
        assert_eq!(c.id as usize, i + 1);
        assert_eq!(c.conditional, c.requirement.is_some());
    }
    t
});
pub fn card(id: u16) -> Result<&'static Card, &'static str> {
    CARDS
        .get(usize::from(id).wrapping_sub(1))
        .ok_or("unknown 19.1C augment id")
}

impl Card {
    pub fn event(&self) -> bool {
        matches!(
            self.id,
            340..=342 | 49 | 178 | 97 | 190 | 70 | 108 | 109 | 135 | 184 | 171 | 196 | 285..=287 | 40 | 87 | 116 | 120 | 133 | 173 | 189 | 191 | 197 | 199 | 243 | 300 | 301 | 321
                ..=323 | 326 | 327
        )
    }
    pub fn compatible(&self, other: &Card) -> bool {
        self.id != other.id
            && !self.excludes.contains(&other.id)
            && !other.excludes.contains(&self.id)
    }
    /// For a supplied selection, the recording is the evidence for shop
    /// eligibility. For generated offers do not guess unknown prerequisites.
    pub fn eligible(&self, stage: usize, owned: &[u16], observed: bool) -> bool {
        (observed || !self.conditional)
            && self.stages.contains(&stage)
            && owned
                .iter()
                .all(|&id| card(id).is_ok_and(|b| self.compatible(b)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_preserves_case_and_exclusions() {
        let distinct = CARDS
            .iter()
            .map(|c| &c.key)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(distinct.len(), 350);
        assert_eq!(CARDS.iter().filter(|c| c.combat.is_some()).count(), 102);
        assert_eq!(
            card(219).unwrap().key.to_lowercase(),
            card(220).unwrap().key.to_lowercase()
        );
        assert_ne!(card(219).unwrap().grant, card(220).unwrap().grant);
        assert!(!card(240).unwrap().eligible(2, &[241], true));
        assert!(!card(163).unwrap().eligible(2, &[], false));
        assert!(card(0).is_err() && card(351).is_err());
        for a in CARDS.iter() {
            assert!(!a.eligible(1, &[], true));
            assert!(a.eligible(a.stages[0], &[], true));
            for &i in &a.excludes {
                assert!(!card(i).unwrap().compatible(a));
            }
        }
    }
}
