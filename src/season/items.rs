//! Item ids are the one-based 19.1C equipment audit ids. Abstract legacy
//! parts are stored separately in Piece.3 and never enter these recipes.
use crate::{combat::Gear, rng::Random, rules::RULES};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Component,
    Tacticians,
    Completed,
    Emblem,
    Artifact,
    Radiant,
    Consumable,
    Other,
}
#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: u16,
    pub key: String,
    pub kind: Category,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gear: Option<Gear>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<[u16; 2]>,
}
pub static ITEMS: LazyLock<Vec<Item>> = LazyLock::new(|| {
    let v: Vec<Item> = serde_json::from_str(include_str!("items.data")).expect("19.1C inventory");
    assert_eq!(v.len(), 174);
    for (i, t) in v.iter().enumerate() {
        assert_eq!(t.id as usize, i + 1);
    }
    v
});
pub fn item(id: u16) -> Option<&'static Item> {
    ITEMS.get(usize::from(id).wrapping_sub(1))
}
pub(crate) fn reroll(id: u16, rng: &mut Random) -> u16 {
    let Some(t) = item(id) else {
        return id;
    };
    if matches!(t.kind, Category::Other | Category::Consumable) {
        return id;
    }
    let pool = ITEMS
        .iter()
        .filter(|x| x.kind == t.kind && x.id != id)
        .collect::<Vec<_>>();
    if pool.is_empty() {
        id
    } else {
        pool[rng.below(pool.len())].id
    }
}

pub fn recipe(a: u16, b: u16) -> Option<u16> {
    if !(1..=10).contains(&a) || !(1..=10).contains(&b) {
        return None;
    }
    let pair = [a.min(b), a.max(b)];
    ITEMS.iter().find(|r| r.recipe == Some(pair)).map(|t| t.id)
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Boosts {
    pub armor_mr: u16,
    pub attack_speed: u16,
    pub regen: u16,
    pub ap: u16,
    pub ad: u16,
    pub health: u16,
    pub health_pct: u16,
    pub contract: bool,
}
impl Boosts {
    pub fn empty(&self) -> bool {
        *self == Self::default()
    }
    pub fn absorb(&mut self, b: Self) {
        self.armor_mr += b.armor_mr;
        self.attack_speed += b.attack_speed;
        self.regen += b.regen;
        self.ap += b.ap;
        self.ad += b.ad;
        self.health += b.health;
        self.health_pct += b.health_pct;
        self.contract |= b.contract;
    }
}
#[derive(Default, Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    pub items: Vec<u16>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fourcing: bool,
    pub cooking_grants: u16,
    pub boosts: Boosts,
    pub ribbons: u16,
    pub fame: u16,
    pub swords: u16,
    pub spent_beats: u16,
    pub caps: u16,
    pub hats: u16,
    pub blades: u16,
    pub intervals: u16,
    pub b_assists: u16,
    pub fights: u8,
}
impl Holder {
    pub fn group(&self, n: usize) -> bool {
        self.items
            .iter()
            .any(|&i| item(i).and_then(|t| t.gear).and_then(Gear::group) == Some(n))
    }
    pub fn has_crown(&self) -> usize {
        self.items
            .iter()
            .filter(|&&i| (11..=13).contains(&i))
            .count()
    }
    fn fit(&self, key: usize, new: u16) -> Option<(u16, Option<usize>)> {
        let t = item(new)?;
        if key < 94 && matches!(new, 167 | 168 | 174) {
            let ok = if new == 174 {
                key == 34
            } else {
                RULES.units[key].has(26)
            };
            return (ok
                && self.items.len() < 3
                && !self
                    .items
                    .iter()
                    .any(|&k| matches!(k, 40 | 130 | 167 | 168 | 174)))
            .then_some((new, None));
        }
        if key >= 94
            || !matches!(
                t.kind,
                Category::Component
                    | Category::Tacticians
                    | Category::Completed
                    | Category::Emblem
                    | Category::Artifact
                    | Category::Radiant
            )
            || self.items.iter().any(|&id| matches!(id, 40 | 130))
        {
            return None;
        }
        let merge = if t.kind == Category::Component {
            self.items.iter().position(|&id| id <= 10)
        } else {
            None
        };
        if merge.is_none() && self.items.len() >= 3 {
            return None;
        }
        let id = if let Some(i) = merge {
            recipe(new, self.items[i])?
        } else {
            new
        };
        if matches!(id, 40 | 130) && self.items.len() != usize::from(merge.is_some()) {
            return None;
        }
        if let Some(g) = item(id)?.gear {
            if g.group().is_some_and(|n| RULES.units[key].has(n)) {
                return None;
            }
            for (i, &v) in self.items.iter().enumerate() {
                if merge != Some(i) && item(v)?.gear.is_some_and(|x| g.conflicts(x)) {
                    return None;
                }
            }
        }
        Some((id, merge))
    }
    pub fn attach(&mut self, key: usize, id: u16) -> Result<bool, &'static str> {
        let (out, merge) = self.fit(key, id).ok_or("holder cannot equip this item")?;
        if let Some(i) = merge {
            self.items[i] = out;
        } else {
            self.items.push(out);
        }
        Ok(merge.is_some())
    }
    pub fn accepts(&self, key: usize, id: u16) -> bool {
        self.accepts_with(key, id, Default::default())
    }
    pub(crate) fn accepts_with(&self, key: usize, id: u16, feature: crate::combat::Band) -> bool {
        if key >= 94 {
            return false;
        }
        match id {
            140..=142 | 154 => !self.items.is_empty(),
            148 => self.items.iter().any(|id| (14..=49).contains(id)),
            149 => !self.boosts.contract,
            150..=153 => RULES.units[key].has(0) || self.group(0) || feature.bits(key) & 1 != 0,
            155..=160 => true,
            _ => self.fit(key, id).is_some(),
        }
    }
    /// Consume one valid item. For the baseline policy, masterwork chooses
    /// the first compatible completed item. Observed picks can call upgrade.
    pub fn apply(
        &mut self,
        key: usize,
        bag: &mut Vec<u16>,
        index: usize,
        rng: &mut Random,
    ) -> Result<bool, &'static str> {
        self.apply_with(key, bag, index, rng, Default::default())
    }
    pub(crate) fn apply_with(
        &mut self,
        key: usize,
        bag: &mut Vec<u16>,
        index: usize,
        rng: &mut Random,
        feature: crate::combat::Band,
    ) -> Result<bool, &'static str> {
        let id = *bag.get(index).ok_or("invalid inventory index")?;
        if !self.accepts_with(key, id, feature) {
            return Err("unsupported consumable or incompatible holder");
        }
        if id != 142 {
            bag.remove(index);
        }
        let b = &mut self.boosts;
        match id {
            140..=142 | 154 => {
                self.caps = 0;
                self.hats = 0;
                self.blades = 0;
                self.intervals = 0;
                for old in self.items.drain(..) {
                    let t = item(old).unwrap();
                    if id == 154 && t.kind == Category::Completed {
                        bag.extend(t.recipe.unwrap());
                        continue;
                    }
                    if id == 140 {
                        bag.push(reroll(old, rng));
                        continue;
                    }
                    bag.push(old);
                }
                if id == 142 {
                    for v in bag.iter_mut().filter(|x| **x == 141) {
                        *v = 140;
                    }
                }
            }
            148 => {
                let slot = self
                    .items
                    .iter()
                    .position(|v| (14..=49).contains(v))
                    .unwrap();
                let radiant = self.upgrade(slot)?;
                grant(bag, radiant);
            }
            149 => b.contract = true,
            150 => b.attack_speed += 12,
            151 => b.health_pct += 15,
            152 => b.ad += 15,
            153 => b.ap += 15,
            155 => b.armor_mr += 10,
            156 => b.attack_speed += 8,
            157 => b.regen += 1,
            158 => b.ap += 8,
            159 => b.ad += 8,
            160 => b.health += 100,
            _ => return self.attach(key, id),
        }
        Ok(false)
    }
    pub fn upgrade(&mut self, slot: usize) -> Result<u16, &'static str> {
        let Some(&value) = self.items.get(slot).filter(|x| (14..=49).contains(*x)) else {
            return Err("expected a completed item slot");
        };
        match value {
            30 => self.blades = 0,
            35 => self.caps = 0,
            _ => (),
        }
        self.items.remove(slot);
        Ok(value + 90)
    }
    pub fn merge(&mut self, key: usize, extra: Self, bag: &mut Vec<u16>) {
        self.boosts.absorb(extra.boosts);
        self.fourcing |= extra.fourcing;
        self.cooking_grants += extra.cooking_grants;
        self.ribbons += extra.ribbons;
        self.fame = (self.fame + extra.fame).min(175);
        self.swords += extra.swords;
        self.spent_beats += extra.spent_beats;
        self.caps += extra.caps;
        self.blades += extra.blades;
        self.intervals += extra.intervals;
        self.b_assists += extra.b_assists;
        self.fights = self.fights.max(extra.fights);
        for id in extra.items {
            if self.attach(key, id).is_err() {
                bag.push(id);
            } else if id == 80 {
                self.hats = extra.hats;
            }
        }
    }
    pub fn loadout(&self, rng: &mut Random) -> Vec<Gear> {
        let mut v: Vec<_> = self.items.iter().filter_map(|&i| item(i)?.gear).collect();
        if let [g @ (Gear::Thief | Gear::RadiantThief)] = v.as_slice() {
            let cat = if *g == Gear::Thief {
                Category::Completed
            } else {
                Category::Radiant
            };
            let mut pool: Vec<_> = ITEMS
                .iter()
                .filter(|x| x.kind == cat)
                .filter_map(|x| x.gear)
                .filter(|x| x != g)
                .collect();
            let a = pool.swap_remove(rng.below(pool.len()));
            pool.retain(|x| !x.conflicts(a));
            v.extend([a, pool[rng.below(pool.len())]]);
        }
        v
    }
}
pub fn can_copy(id: u16, key: usize) -> bool {
    RULES.units.get(key).is_some_and(|s| match id {
        145 => s.cost == 1,
        146 => s.cost <= 3,
        147 => true,
        _ => false,
    })
}
pub fn inactive_emblem(active: u32, rng: &mut Random) -> Option<u16> {
    let choices: Vec<_> = ITEMS
        .iter()
        .filter_map(|item| {
            let group = item.gear?.group()?;
            (item.kind == Category::Emblem && active & (1 << group) == 0).then_some(item.id)
        })
        .collect();
    (!choices.is_empty()).then(|| choices[rng.below(choices.len())])
}

pub fn grant(bag: &mut Vec<u16>, id: u16) {
    if id == 142 {
        for v in bag.iter_mut().filter(|x| **x == 141) {
            *v = 140;
        }
    }
    bag.push(if id == 141 && bag.contains(&142) {
        140
    } else {
        id
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_pairs_are_distinct_and_symmetric() {
        let mut seen = std::collections::BTreeSet::new();
        for a in 1..=10 {
            for b in a..=10 {
                let target = recipe(a, b).unwrap();
                assert!(seen.insert(target));
                assert_eq!(recipe(b, a), Some(target));
                let mut h = Holder::default();
                let k = (0..94)
                    .find(|&k| {
                        let mut v = h.clone();
                        v.attach(k, b).unwrap();
                        v.accepts(k, a)
                    })
                    .unwrap();
                assert_eq!(h.attach(k, a), Ok(false));
                assert_eq!(h.attach(k, b), Ok(true));
                assert_eq!(h.items, [target]);
            }
        }
        assert_eq!(seen.len(), 55);
        assert_eq!(
            item(recipe(2, 6).unwrap()).unwrap().gear,
            Some(Gear::Shojin)
        );
        assert_eq!(recipe(9, 10), Some(12));
        assert_eq!(ITEMS.iter().filter(|r| r.gear.is_some()).count(), 140);
    }
    #[test]
    fn masterwork_splits_and_returned_items_preserve_inventory() {
        let mut rng = Random::seed(&[20]);
        for original in 14..=49 {
            let mut h = Holder::default();
            h.items.push(original);
            let mut bag = vec![148];
            h.apply(0, &mut bag, 0, &mut rng).unwrap();
            assert!(h.items.is_empty());
            assert_eq!(bag, [original + 90]);
            assert_eq!(item(bag[0]).unwrap().kind, Category::Radiant);
            let g = item(bag[0]).unwrap().gear.unwrap();
            assert!(g.radiant(), "{original}");
        }
        let mut bag = vec![154, 142, 160];
        let mut h = Holder {
            items: vec![12, recipe(2, 6).unwrap()],
            ..Default::default()
        };
        h.apply(1, &mut bag, 0, &mut rng).unwrap();
        assert_eq!(bag, [142, 160, 12, 2, 6]);
        grant(&mut bag, 141);
        assert_eq!(bag.last(), Some(&140));
        h.apply(1, &mut bag, 1, &mut rng).unwrap();
        assert_eq!(h.boosts.health, 100);
        h.attach(1, 6).unwrap();
        h.apply(1, &mut bag, 0, &mut rng).unwrap();
        assert_eq!(bag.first(), Some(&142));
        assert!(h.items.is_empty());
        assert_eq!(bag.last(), Some(&6));
    }
    #[test]
    fn gloves_fill_three_slots_without_persisting_rolls() {
        let mut rng = Random::seed(&[22]);
        for id in [40, 130] {
            let mut h = Holder::default();
            h.attach(1, id).unwrap();
            assert!(!h.accepts(1, 2));
            for _ in 0..128 {
                let g = h.loadout(&mut rng);
                assert_eq!(g.len(), 3);
                assert!(g.iter().all(|x| x.radiant() == (id == 130)));
                assert!(!g[1].conflicts(g[2]));
            }
            assert_eq!(h.items, vec![id]);
        }
    }
}
