//! Integer (1/100 of one percent) archival weights. No latest-patch fetches.
//! The separate component marginals never grant a second set of items.
use crate::rng::Random;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reward {
    Gold,
    Pan,
    Gloves,
    Spatula,
    RadiantGloves,
    ComponentAnvil,
    Crown,
    CompletedAnvil,
    Radiant,
    Component,
    Grey,
    Blue,
    GoldOrb,
    Prism,
    Reforger,
    Remover,
    LesserDuplicator,
    Duplicator,
    ArtifactAnvil,
    Masterwork,
    RadiantChest,
    Tier1,
    Tier2,
    Tier3,
    Tier4,
    Tier5,
}

pub type Bundle = BTreeMap<Reward, u16>;

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// One-based row in the 19.1C probability audit. Never a probability rank.
    pub row: u16,
    pub outcome: String,
    pub weight: u16,
    #[serde(default, skip_serializing_if = "Bundle::is_empty")]
    pub bundle: Bundle,
}
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Event,
    Marginal,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Table {
    pub table: String,
    pub kind: Kind,
    pub total: u16,
    pub entries: Vec<Entry>,
}

pub static TABLES: LazyLock<Vec<Table>> = LazyLock::new(|| {
    let data: Vec<Table> =
        serde_json::from_str(include_str!("odds.data")).expect("19.1C probability data");
    for t in &data {
        assert_eq!(
            usize::from(t.total),
            t.entries
                .iter()
                .map(|e| usize::from(e.weight))
                .sum::<usize>()
        );
    }
    data
});

pub fn table(name: &str) -> Result<&'static Table, &'static str> {
    TABLES
        .iter()
        .find(|t| t.table == name)
        .ok_or("unknown 19.1C probability table")
}
impl Table {
    pub fn exact(&self) -> bool {
        self.total == 10000
    }
    pub fn observed(&self, row: u16) -> Result<&Entry, &'static str> {
        self.entries
            .iter()
            .find(|e| e.row == row)
            .ok_or("observed row does not belong to this table")
    }
    fn interval(&self, mut ticket: u16) -> Option<&Entry> {
        for part in &self.entries {
            if ticket < part.weight {
                return Some(part);
            }
            ticket -= part.weight;
        }
        None
    }
    /// Standalone draws of marginals are useful for audit, never for awarding loot.
    pub fn draw(&self, rng: &mut Random) -> Result<&Entry, &'static str> {
        if !self.exact() {
            return Err("table does not sum to 100.00%. Supply an observed row instead");
        }
        self.interval(rng.below(10000) as u16)
            .ok_or("invalid probability intervals")
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Loot {
    pub row: u16,
    pub opened: Vec<u16>,
    pub rewards: Bundle,
}

/// A stage bundle is sampled once. Explicit observations must be supplied for
/// stages 3/4. Unknown champion or item identities remain typed entitlements.
pub fn loot(stage: usize, observed: Option<u16>, rng: &mut Random) -> Result<Loot, &'static str> {
    use Reward::*;
    if !(1..=4).contains(&stage) {
        return Err("loot distribution unavailable for this stage");
    }
    let t = table(&format!("loot_{stage}"))?;
    let entry = match observed {
        Some(row) => t.observed(row)?,
        None => t.draw(rng)?,
    };
    let mut loot = Loot {
        row: entry.row,
        opened: Vec::new(),
        rewards: Bundle::new(),
    };
    for (&key, &count) in &entry.bundle {
        let name = match key {
            Grey => {
                if stage < 3 {
                    "grey_1_2"
                } else {
                    "grey_3"
                }
            }
            Blue => {
                if stage < 4 {
                    "blue_1_3"
                } else {
                    "blue_4"
                }
            }
            GoldOrb if stage >= 2 => {
                if stage < 4 {
                    "gold_2_3"
                } else {
                    "gold_4"
                }
            }
            Prism if stage >= 3 => "prism_3",
            GoldOrb | Prism => return Err("orb unavailable for stage"),
            _ => {
                *loot.rewards.entry(key).or_default() += count;
                continue;
            }
        };
        let source = table(name)?;
        for _ in 0..count {
            let result = source.draw(rng)?;
            loot.opened.push(result.row);
            for (&k, &n) in &result.bundle {
                *loot.rewards.entry(k).or_default() += n;
            }
        }
    }
    Ok(loot)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn row_partition_and_all_exact_ticket_intervals() {
        let mut rows = vec![];
        let mut exact = 0;
        let mut count = 0;
        for t in TABLES.iter() {
            rows.extend(t.entries.iter().map(|e| e.row));
            if t.exact() {
                exact += 1;
                count += t.entries.len();
                let mut observed = BTreeMap::<u16, u16>::new();
                for n in 0..10000 {
                    *observed.entry(t.interval(n).unwrap().row).or_default() += 1;
                }
                for e in &t.entries {
                    assert_eq!(observed.get(&e.row).copied().unwrap_or(0), e.weight);
                }
                assert!(t.interval(10000).is_none());
            }
        }
        rows.sort();
        assert_eq!(rows, (1..=184).collect::<Vec<_>>());
        assert_eq!((TABLES.len(), exact, count), (23, 15, 90));
        assert_eq!(table("even_components").unwrap().kind, Kind::Marginal);
    }
    #[test]
    fn malformed_tables_never_consume_a_draw() {
        let mut a = Random::seed(&[10]);
        for t in TABLES.iter().filter(|t| !t.exact()) {
            assert!(t.draw(&mut a).is_err());
            assert!(t.observed(t.entries[0].row).is_ok());
        }
        assert!(loot(3, Some(72), &mut a).is_err());
        assert!(loot(4, None, &mut a).is_err());
        assert_eq!(a.tie(), Random::seed(&[10]).tie());
    }
    #[test]
    fn explicit_stage_profile_opens_only_the_listed_orbs() {
        let l = loot(3, Some(86), &mut Random::seed(&[40])).unwrap();
        assert_eq!(l.rewards.get(&Reward::Component), Some(&3));
        assert_eq!(l.opened.len(), 2);
        assert!((146..=150).contains(&l.opened[0]));
        assert!((161..=167).contains(&l.opened[1]));
        for s in 1..=4 {
            for e in &table(&format!("loot_{s}")).unwrap().entries {
                let p = loot(s, Some(e.row), &mut Random::seed(&[13])).unwrap();
                assert_eq!(
                    p.rewards.get(&Reward::Component),
                    e.bundle.get(&Reward::Component)
                );
                assert!(!p.rewards.keys().any(|v| matches!(
                    v,
                    Reward::Grey | Reward::Blue | Reward::GoldOrb | Reward::Prism
                )));
            }
        }
    }
}
