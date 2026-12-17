//! Stateful item bonuses for the optional calibrated profile. Only holders
//! need the counters and the deferred-damage buffer.
use super::{Gear, Study};
use crate::unit::{round, Unit};
use Gear::*;

type Installments = [Vec<(usize, i32)>; 16];
#[derive(Default, Clone)]
pub(crate) struct ArtifactState {
    pub range: i32,
    pub bond: Option<usize>,
    pub empowered: bool,
    pub manazane: i32,
    pub invulnerable: i32,
    pub mail: i32,
    pub mail_due: i32,
    pub swings: u16,
    pub executes: u16,
    pub income: super::progress::ArtifactIncome,
    pub hats: u16,
    pub mana_gain: i32,
    pub stored: i32,
    pub jewels: Option<Box<[i32; crate::combat::entities::MAX_ACTORS]>>,
    pub delayed: Option<Box<Installments>>,
    pub pulled: Option<usize>,
}

impl Gear {
    pub(crate) fn artifact(self) -> bool {
        matches!(
            self,
            AegisOfDawn
                | AegisOfDusk
                | BlightingJewel
                | CappaJuice
                | Dawncore
                | DeathsDefiance
                | EternalPact
                | Fishbones
                | ForbiddenIdol
                | Gambler
                | GoldCollector
                | HellfireHatchet
                | HorizonFocus
                | Hullcrusher
                | InfinityForce
                | LichBane
                | LightshieldCrest
                | LudensTempest
                | Manazane
                | Mittens
                | MogulsMail
                | RapidFirecannon
                | SeekersArmguard
                | SilvermereDawn
                | StatikkShiv
                | TalismanOfAscension
                | TheIndomitable
                | TitanicHydra
                | VoidGauntlet
                | WitsEnd
                | ZhonyasParadox
        )
    }
}
impl Study {
    pub(super) fn add_artifact(&mut self, item: Gear) {
        if !item.artifact() {
            return;
        }
        let s = self.artifact.get_or_insert_with(Default::default);
        match item {
            RapidFirecannon => s.range += 1,
            Fishbones => s.range += 2,
            DeathsDefiance => s.delayed = Some(Default::default()),
            BlightingJewel => s.jewels = Some(Box::new([0; crate::combat::entities::MAX_ACTORS])),
            _ => (),
        }
    }
}

impl Unit {
    pub(crate) fn artifact(&self) -> Option<&ArtifactState> {
        self.study.as_ref()?.artifact.as_deref()
    }
    pub(crate) fn artifact_mut(&mut self) -> Option<&mut ArtifactState> {
        self.study.as_mut()?.artifact.as_deref_mut()
    }
    pub(crate) fn phased(&self, t: i32) -> bool {
        self.artifact().is_some_and(|s| s.invulnerable > t)
    }
    pub(crate) fn shield_amount(&mut self, amount: i32) -> i32 {
        let total = self.received(amount);
        if self.wears(ForbiddenIdol) && self.hp > 0 {
            let hp = total * 40 / 100;
            self.max += hp;
            self.hp += hp;
            total - hp
        } else {
            total
        }
    }
    pub(crate) fn relic_speed(&self, speed: i32) -> i32 {
        if self.wears(SilvermereDawn) {
            return 50;
        }
        if self.wears(HellfireHatchet) {
            return speed + round(self.stats().speed * (self.max - self.hp) * 150 / self.max);
        }
        speed
    }
    pub(crate) fn artifact_cast(&mut self, t: i32) {
        if self.wears(LichBane) {
            self.artifact_mut().unwrap().empowered = true;
        }
        if self.wears(Manazane) && self.casts == 1 {
            self.artifact_mut().unwrap().manazane = t + 20;
        }
        if self.wears(Dawncore) && self.cap > 15 {
            self.cap = round(self.cap * 95).max(15);
            self.mana = self.mana.min(self.cap);
        }
    }
    pub(crate) fn artifact_tick(&mut self, t: i32) {
        let Some(state) = self.artifact_mut() else {
            return;
        };
        if t == state.mail_due && state.mail == 35 {
            state.income.mail += 1;
            state.mail_due += 44;
        }
        if t <= state.manazane {
            state.mana_gain += 550;
        }
        let amount = std::mem::take(&mut state.mana_gain);
        if amount > 0 && self.cap > 0 && !matches!(self.key, 1 | 55 | 92) {
            // This grant is specifically a post-cast refund. A generic lock
            // must not cancel it for champions with a long cast animation.
            let lock = std::mem::take(&mut self.lock);
            self.gain(amount, t);
            self.lock = lock;
        }
        if t == 88 && self.wears(TalismanOfAscension) {
            self.hp += self.max;
            self.max *= 2;
            self.regen += 12;
            self.amp += 120;
        }
        if t % 4 == 0 && self.wears(VoidGauntlet) {
            let value = self.max / 40;
            self.artifact_mut().unwrap().stored += value;
        }
    }
    /// Distribute half of unabsorbed damage over the next 16 ticks.
    /// The residual is carried by the last instalment, never by overkill.
    pub(crate) fn defer_hit(&mut self, raw: i32, t: i32, source: usize) -> i32 {
        let Some(buffer) = self.artifact_mut().and_then(|r| r.delayed.as_mut()) else {
            return 0;
        };
        let n = raw / 2;
        for dt in 1..=16 {
            let amount = n * dt / 16 - n * (dt - 1) / 16;
            if amount > 0 {
                buffer[((t + dt) % 16) as usize].push((source, amount));
            }
        }
        n
    }
    pub(crate) fn artifact_damaged(&mut self, t: i32) {
        if self.wears(MogulsMail) && self.artifact().unwrap().mail < 35 {
            let a = self.artifact_mut().unwrap();
            a.mail += 1;
            if a.mail == 35 {
                a.income.mail += 1;
                a.mail_due = t + 44;
            }
            self.armor += 1;
            self.resist += 1;
            self.max += 3;
            self.hp += 3;
        }
        if self.wears(ZhonyasParadox) && self.hp * 5 <= self.max * 2 {
            self.study.as_mut().unwrap().items.remove(ZhonyasParadox);
            self.artifact_mut().unwrap().invulnerable = t + 12;
            self.stun = 0;
            self.slow = 0;
        }
    }
    pub(crate) fn artifact_takedown(&mut self, kill: bool) {
        if kill && self.wears(RapidFirecannon) {
            self.artifact_mut().unwrap().range += 1;
        }
        if self.wears(SeekersArmguard) {
            self.armor += 20;
            self.resist += 20;
            self.power += 20;
        }
        if self.wears(CappaJuice) {
            self.artifact_mut().unwrap().hats += 1;
            self.bonus += 1;
            self.power += 1;
        }
    }
}
