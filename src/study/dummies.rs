//! A dummy has a deployment cell and a panel of its own. The supplied HP
//! excludes equipment. Item ids are from the same one-based inventory.
use super::{Gear, OpeningChoices};
use crate::season::items::item;
use serde::{Deserialize, Serialize};

/// None of the three defensive stats is present in the 19.1C tooltip.
/// Use one recorded panel for this battle, independent of the dead ally.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatuePanel {
    pub health: i32,
    #[serde(default)]
    pub armor: i32,
    #[serde(default)]
    pub resist: i32,
}
impl StatuePanel {
    pub(crate) fn valid(self) -> bool {
        (1..=500000).contains(&self.health)
            && (0..=1000).contains(&self.armor)
            && (0..=1000).contains(&self.resist)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dummy {
    pub source: u16,
    pub cell: i32,
    pub health: i32,
    #[serde(default)]
    pub armor: i32,
    #[serde(default)]
    pub resist: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<u16>,
}
impl Dummy {
    // Reserved for neutral encounters. Deliberately not a valid augment id.
    pub(crate) fn scuttle(cell: i32, health: i32, armor: i32, resist: i32) -> Self {
        Self {
            source: u16::MAX,
            cell,
            health,
            armor,
            resist,
            items: vec![],
        }
    }
    pub(crate) fn gear(&self) -> Vec<Gear> {
        match self.source {
            184 => vec![Gear::Belt; 3],
            135 => std::iter::once(Gear::Thief)
                .chain(self.items.iter().filter_map(|&k| item(k)?.gear))
                .collect(),
            _ => Vec::new(),
        }
    }
    pub(crate) fn name(&self) -> &'static str {
        match self.source {
            70 => "tower",
            108 => "converted",
            109 => "sacrifice",
            135 => "armor_rack",
            184 => "pinata",
            u16::MAX => "scuttle",
            _ => unreachable!(),
        }
    }
}
pub(super) fn check(
    v: &[Dummy],
    team: &[crate::rules::Piece],
    choices: OpeningChoices,
) -> Result<(), &'static str> {
    if v.len() > 3 {
        return Err("too many dummy effects");
    }
    for (i, d) in v.iter().enumerate() {
        if !(0..28).contains(&d.cell)
            || !(1..=500000).contains(&d.health)
            || !(0..=1000).contains(&d.armor)
            || !(0..=1000).contains(&d.resist)
            || !matches!(d.source, 70 | 108 | 109 | 135 | 184)
            || team.iter().any(|u| u.2 == d.cell)
            || choices.idol == Some(d.cell)
            || choices.copies & (1 << d.cell) != 0
            || v[..i]
                .iter()
                .any(|x| x.cell == d.cell || x.source == d.source)
        {
            return Err("invalid dummy panel, source, or occupied cell");
        }
        if d.source == 135 {
            if d.items.len() != 2
                || d.items
                    .iter()
                    .any(|x| !crate::season::armory::recommended(33).contains(x))
            {
                return Err("armor rack expects two observed tank items");
            }
        } else if !d.items.is_empty() {
            return Err("unexpected dummy items");
        }
    }
    Ok(())
}
