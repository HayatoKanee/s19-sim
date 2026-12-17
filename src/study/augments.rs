//! Explicit combat-only selections. Badge text never activates an effect.
//! Order these variants by their serialized tag for mirrored RNG orientation.
use super::Study;
use crate::grid::DIST;
use crate::rules::{Piece, RULES};
use crate::unit::{round, Unit};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Augment {
    ArcaneViktory,
    ArmedAndGenerous,
    Ascension,
    AxeCrescendo,
    BaronsLair,
    BattleOfTheBands,
    BeltOverflow,
    BiteMarks,
    BodyguardTraining,
    BoxingLessons,
    CelestialBlessing,
    CelestialBlessingIi,
    CelestialBlessingIii,
    ComebackStory,
    CookingPot,
    Corrosion,
    CritRune,
    CritRunePlus,
    CryMeARiver,
    CursedCrown,
    CyberneticImplants,
    CyberneticUplink,
    DancinNPrancin,
    DeadlierBlades,
    DeadlierCaps,
    Deathbringer,
    DigOnThis,
    DoubleTrouble,
    EarlyLearnings,
    Electrocharge,
    ElectrochargeIi,
    Espresso,
    FighterFlight,
    FighterFlightIi,
    FindYourCenter,
    Flexible,
    FocusedFire,
    ForeverBurningBrighter,
    Fourcing,
    GatheringStorm,
    GiantAndMighty,
    GildedSteel,
    GlassCannon,
    #[serde(rename = "glass_cannon_ii")]
    GlassCannonGold,
    GroupHug,
    #[serde(rename = "group_hug_ii")]
    GroupHugGold,
    HealingOrbs,
    HealingOrbsIi,
    HeartOfSteel,
    HesElectric,
    HoldTheLine,
    ImmortalizedInTheater,
    InfinityProtection,
    InvestmentStrategy,
    InvestmentStrategyIi,
    ItsMeBaby,
    JeweledLotus,
    JeweledLotusIi,
    LateGameScaling,
    LegionOfThrees,
    LifeguardOnDuty,
    LightUpTheSky,
    MadScience,
    MakeshiftArmor,
    MakeshiftArmorIi,
    ManagementTrack,
    ManagementTrackPlus,
    NoScoutNoPivot,
    OurHeartsAligned,
    PainIntoPassion,
    PartialAscension,
    PlotArmor,
    PunchLine,
    RareCollection,
    RockAllNite,
    RunningWild,
    SeraphimsStaff,
    SmallSquad,
    SoloPlate,
    SoulAwakening,
    SpiritOfRedemption,
    StakeholderManagement,
    StakeholderManagementPlus,
    StrangeDuet,
    StrangeDuetIi,
    StrangeDuetIii,
    SubmitToThePit,
    SweetTreats,
    SwordOverflow,
    TheDrop,
    TheDropIi,
    TheGoldenDragon,
    TibbersICantSeeTheStage,
    TonsOfStats,
    #[serde(rename = "tons_of_stats_ii")]
    TonsOfStatsGold,
    TwinGuardians,
    Urf,
    Verticality,
    VerticalityIi,
    VerticalityIii,
    WandOverflow,
    WeStickTogether,
}

/// Precompute counts from the observed deployment only. Local row 0 is
/// frontmost on both sides and adjacent bonuses use physical hex distance.
pub(crate) struct Bonuses {
    pub flat: i32,
    stats: i32,
    speed: i32,
    adjacent: i32,
    backline: i32,
    triggered: Triggers,
}

#[derive(Default, Clone, Copy)]
pub(crate) struct Triggers {
    amp12: i32,
    pub plot_armor: bool,
    focused: bool,
    espresso: bool,
    river: bool,
    glass: i32,
}

impl Bonuses {
    pub fn new(team: &[Piece], selected: &[Augment]) -> Option<Self> {
        use Augment::*;
        if selected.is_empty() {
            return None;
        }
        let picked = |a| i32::from(selected.contains(&a));
        let count = team.iter().filter(|p| p.2 < 7).count() as i32;
        let gated = team
            .iter()
            .filter(|p| RULES.units[p.0].gated)
            .fold(0u128, |mask, p| mask | (1 << p.0))
            .count_ones() as i32;
        let rare = picked(RareCollection) * gated;
        let stats = 4 * picked(TonsOfStats) + 8 * picked(TonsOfStatsGold);
        Some(Self {
            flat: 11 * stats + 40 * rare + 30 * count * picked(BoxingLessons),
            stats,
            speed: stats + 3 * rare + 10 * picked(Espresso),
            adjacent: 7 * picked(GroupHug) + 10 * picked(GroupHugGold),
            backline: 16 * picked(GlassCannon) + 25 * picked(GlassCannonGold),
            triggered: Triggers {
                amp12: 35 * picked(Ascension) + 20 * picked(PartialAscension),
                focused: selected.contains(&FocusedFire),
                plot_armor: selected.contains(&PlotArmor),
                espresso: selected.contains(&Espresso),
                river: selected.contains(&CryMeARiver),
                glass: 0,
            },
        })
    }

    pub fn apply(&self, u: &mut Unit, team: &[Piece], cell: i32) {
        let nearby = team
            .iter()
            .filter(|p| DIST[28 + cell as usize][28 + p.2 as usize] == 1)
            .count() as i32;
        let defenses =
            self.stats + 10 * i32::from(self.triggered.plot_armor) + self.adjacent * nearby;
        u.armor += defenses;
        u.resist += defenses;
        u.bonus += self.stats + 10 * i32::from(self.triggered.focused);
        u.power += self.stats;
        u.tempo += round(u.stats().speed * self.speed);
        u.regen += i32::from(self.triggered.river);
        // This precedes both opening item grants and the K/DA cap change.
        if u.key != 1 && self.stats > 0 {
            u.mana = (u.mana + self.stats).min(u.stats().cap);
        }
    }

    pub fn install(&self, u: &mut Unit, cell: i32) {
        let study = u.study.get_or_insert_with(Default::default);
        study.triggers = self.triggered;
        if cell >= 21 {
            study.triggers.glass = self.backline;
        }
        if matches!(u.key, 55 | 92) {
            u.mana = 0;
        }
    }
}

impl Study {
    pub fn glass(&self) -> i32 {
        self.triggers.glass
    }
}

impl Unit {
    pub(crate) fn timed_augment(&mut self, t: i32) {
        if self.hp == 0 {
            return;
        }
        let Some(s) = &self.study else { return };
        let a = s.triggers;
        if t % 20 == 0 && a.focused {
            self.bonus += 4;
        }
        if t == 48 {
            self.amp += a.amp12;
            if a.espresso {
                let base = self.stats().speed;
                self.tempo += round(base * 30) - round(base * 10);
            }
            self.regen += 2 * i32::from(a.river);
        }
    }
}

impl Augment {
    pub fn calibrated_only(self) -> bool {
        use Augment::*;
        !matches!(
            self,
            Ascension
                | BoxingLessons
                | CryMeARiver
                | Espresso
                | FocusedFire
                | GlassCannon
                | GlassCannonGold
                | GroupHug
                | GroupHugGold
                | PartialAscension
                | PlotArmor
                | RareCollection
                | TonsOfStats
                | TonsOfStatsGold
        )
    }
}
