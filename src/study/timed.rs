//! Observed equipment additions. The holder is addressed by original deployment
//! index, independent of pathing, retargeting or later occupation of its hex.
use super::Gear;
use crate::unit::Unit;

#[derive(Debug, Clone, Copy)]
pub struct GearEvent {
    pub(crate) tick: i32,
    pub(crate) holder: usize,
    pub(crate) item: Gear,
    pub(crate) replaces: Option<Gear>,
    pub(crate) health: i32,
    pub(crate) growth: i32,
}

impl Gear {
    pub fn component(self) -> bool {
        use Gear::*;
        matches!(
            self,
            Belt | Bow | Cloak | Gloves | Rod | Sword | Tear | Vest
        )
    }
}

impl GearEvent {
    pub fn new(tick: i32, holder: usize, item: Gear) -> Result<Self, &'static str> {
        if !(1..=crate::combat::LIMIT).contains(&tick)
            || holder >= 56
            || !(item.component()
                || matches!(item, Gear::Visage | Gear::Morello | Gear::ArcanistEmblem))
        {
            return Err("expected a supported timed item on a deployed holder");
        }
        Ok(Self {
            tick,
            holder,
            item,
            replaces: None,
            health: item.health(),
            growth: 0,
        })
    }

    /// The displayed final item must use the recorded component in its recipe.
    /// Validation of the occupied slot lives in the study input layer.
    pub fn replacing(mut self, part: Gear) -> Result<Self, &'static str> {
        use crate::season::items::{item, ITEMS};
        if !part.component()
            || !ITEMS
                .iter()
                .filter(|x| x.gear == Some(self.item))
                .filter_map(|x| x.recipe)
                .any(|recipe| {
                    recipe
                        .iter()
                        .any(|&p| item(p).and_then(|x| x.gear) == Some(part))
                })
        {
            return Err("the recorded component does not build this item");
        }
        self.replaces = Some(part);
        self.health -= part.health();
        Ok(self)
    }

    pub(crate) fn apply(self, units: &mut [Unit]) {
        let Some(u) = units.get_mut(self.holder).filter(|u| u.hp > 0) else {
            return;
        };
        let mut study = u.study.take().unwrap_or_default();
        if let Some(part) = self.replaces {
            study.remove_component(u, part);
        }
        study.install(u, self.item, None, 0);
        let mut delta = self.health;
        if u.casts == 0 {
            u.growth += self.growth;
        } else {
            delta += self.growth;
        }
        u.max = (u.max + delta).max(1);
        u.hp = (u.hp + delta).clamp(1, u.max);
        u.study = Some(study);
    }
}
