// Families used by the input validator. Each item still has its own stats.
use super::Gear;
impl Gear {
    pub(crate) const COUNT: usize = Self::ZzrotPortal as usize + 1;
    pub(crate) fn ordinary(self) -> Option<Self> {
        use Gear::*;
        match self {
            RadiantAdaptive => Some(Adaptive),
            RadiantArchangel => Some(Archangel),
            RadiantBloodthirster => Some(Bloodthirster),
            RadiantBlue => Some(Blue),
            RadiantBramble => Some(Bramble),
            RadiantCrownguard => Some(Crownguard),
            RadiantDeathblade => Some(Deathblade),
            RadiantDeathcap => Some(Deathcap),
            RadiantDragonClaw => Some(DragonClaw),
            RadiantEdgeOfNight => Some(EdgeOfNight),
            RadiantEvenshroud => Some(Evenshroud),
            RadiantFlail => Some(Flail),
            RadiantGauntlet => Some(Gauntlet),
            RadiantGiantSlayer => Some(GiantSlayer),
            RadiantGunblade => Some(Gunblade),
            RadiantHand => Some(Hand),
            RadiantInfinity => Some(Infinity),
            RadiantIonicSpark => Some(IonicSpark),
            RadiantKraken => Some(Kraken),
            RadiantLastWhisper => Some(LastWhisper),
            RadiantMorello => Some(Morello),
            RadiantNashor => Some(Nashor),
            RadiantQuicksilver => Some(Quicksilver),
            RadiantRageblade => Some(Rageblade),
            RadiantRedBuff => Some(RedBuff),
            RadiantShojin => Some(Shojin),
            RadiantSteadfast => Some(Steadfast),
            RadiantSterak => Some(Sterak),
            RadiantStoneplate => Some(Stoneplate),
            RadiantSunfire => Some(Sunfire),
            RadiantThief => Some(Thief),
            RadiantTitan => Some(Titan),
            RadiantVisage => Some(Visage),
            RadiantVoidStaff => Some(VoidStaff),
            RadiantVow => Some(Vow),
            RadiantWarmog => Some(Warmog),
            _ => None,
        }
    }
    pub fn extended(self) -> bool {
        self > Self::Warmog
    }
    pub fn radiant(self) -> bool {
        self.ordinary().is_some()
    }
}
