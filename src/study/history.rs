//! Prior observations supplied with one deployment. Ring colors are optional
//! per-cast replay observations. Prospective deployments reject that field.
use super::{Augment, Gear, Model, OpeningChoices};
use crate::rules::{Piece, RULES};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Color {
    Red,
    Green,
    Blue,
    Gold,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HolderHistory {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<Color>,
    #[serde(default, skip_serializing_if = "crate::season::items::Boosts::empty")]
    pub boosts: crate::season::items::Boosts,
    pub cell: i32,
    pub fights: u8,
    pub cap_takedowns: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hats: Option<u16>,
    pub blade_takedowns: u16,
    pub heart_intervals: u16,
    pub cooking_grants: u16,
    pub ribbon_kills: u16,
    pub sword_takedowns: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spent_beats: Option<u16>,
    pub fame: Option<u16>,
    pub quest_gold: Option<u16>,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AugmentHistory {
    // A season already paid the nearest holder before planning. Recorded
    // lineups carry prior grants and infer the current one at deployment.
    #[serde(skip)]
    #[doc(hidden)]
    pub cooking_applied: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fan_stars: Option<u16>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub solo_leveling: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roll_health: Option<u16>,
    pub heat: Option<u16>,
    pub pvp_rounds: Option<u8>,
    pub interest: Option<u16>,
    pub lost_health: Option<u16>,
    pub executions: Option<u16>,
    pub gifts: Option<u16>,
    pub bling: Option<u16>,
    pub idol_takedowns: Option<u16>,
    pub lightning_kills: Option<u16>,
    pub four_cost_cell: Option<i32>,
    pub shared_trait: Option<u8>,
    pub extra_spots: Vec<i32>,
    pub running_wild: Vec<i32>,
    pub units: Vec<HolderHistory>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dummies: Vec<super::Dummy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub statue_panel: Option<super::StatuePanel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mix: Option<[u8; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tour: Option<crate::season::tours::Opening>,
}
impl AugmentHistory {
    pub fn check(
        &self,
        team: &[Piece],
        gear: &[Vec<Gear>],
        tags: &[Augment],
        choices: OpeningChoices,
        model: Model,
    ) -> Result<(), &'static str> {
        use Augment::*;
        if let Some(tour) = self.tour {
            let c = choices.feature.grouped(team, gear, model);
            if model != Model::Calibrated
                || tour.heart && c[6] < 7
                || tour.pentakill && c[2] < 7
                || tour.remix && c[7] < 5
                || tour.girls
                    && super::lineup::Lineup::from(team, gear, model, &c, choices).stars < 21
                || tour
                    .lightbringer
                    .is_some_and(|k| k >= 94 || !tour.pentakill)
            {
                return Err("invalid tour opening or unmet trait requirement");
            }
        }
        if let Some(levels) = self.mix {
            let n = super::lineup::grouped(team, gear, model)[18];
            if n < 2
                || model != Model::Calibrated
                || choices.mix
                || levels.iter().any(|&x| x > 10)
                || levels.iter().sum::<u8>() > super::mix::balance(n, [0; 4]).iter().sum()
            {
                return Err("invalid decibel mix, inactive trait, or duplicate health preset");
            }
        }
        if self.statue_panel.is_some_and(|p| {
            !p.valid() || model != Model::Calibrated || !tags.contains(&ImmortalizedInTheater)
        }) {
            return Err("a valid statue panel requires immortalized_in_theater and calibrated");
        }
        if !self.dummies.is_empty() {
            if model != Model::Calibrated {
                return Err("dummy observations require calibrated");
            }
            super::dummies::check(&self.dummies, team, choices)?;
        }
        if self.solo_leveling && (model != Model::Calibrated || team.len() != 1 || team[0].0 == 90)
        {
            return Err("solo leveling requires one single-slot unit");
        }
        let has = |a| tags.contains(&a);
        if self
            .roll_health
            .is_some_and(|v| model != Model::Calibrated || !matches!(v, 160 | 250 | 410))
        {
            return Err("invalid observed roll bonus health");
        }
        if model != Model::Calibrated && tags.iter().any(|a| a.calibrated_only()) {
            return Err("this augment requires calibrated");
        }
        if self
            .fan_stars
            .is_some_and(|v| v > 94 || !team.iter().any(|p| p.0 == 31))
        {
            return Err("prior three-star promotions require a deployed fan reward holder");
        }
        if self
            .heat
            .is_some_and(|n| n > 10000 || !team.iter().any(|p| p.0 == 5))
        {
            return Err("heat requires a deployed heat holder");
        }
        let conditions = [
            (self.pvp_rounds.map(u16::from), has(EarlyLearnings)),
            (
                self.interest,
                has(InvestmentStrategy) || has(InvestmentStrategyIi),
            ),
            (self.lost_health, has(ComebackStory)),
            (self.executions, has(GatheringStorm)),
            (self.gifts, has(ForeverBurningBrighter)),
            (self.bling, has(PainIntoPassion) && !choices.b_side),
            (self.idol_takedowns, has(Deathbringer)),
        ];
        if conditions
            .iter()
            .any(|(n, required)| n.is_some() != *required)
        {
            return Err("prior augment counters must match the recorded choices, including zero");
        }
        if self.lightning_kills.is_some() && !has(HesElectric)
            || self.lightning_kills.is_some_and(|n| n > 1000)
            || self.interest.is_some_and(|n| n > 1000)
            || self.lost_health.is_some_and(|n| n > 1000)
            || self.executions.is_some_and(|n| n > 1000)
            || self.idol_takedowns.is_some_and(|n| n > 2000)
        {
            return Err("invalid history for this opening");
        }
        if has(BodyguardTraining) && choices.player == 0 {
            return Err("bodyguard_training requires an observed player level");
        }
        if self.four_cost_cell.is_some_and(|cell| {
            !has(Fourcing)
                || !team
                    .iter()
                    .any(|u| u.2 == cell && RULES.units[u.0].cost == 4)
        }) {
            return Err("fourcing must identify an observed four-cost holder");
        }
        if has(WeStickTogether) != self.shared_trait.is_some()
            || self.shared_trait.is_some_and(|g| g >= 27)
        {
            return Err("we_stick_together requires a valid group index");
        }
        let holders = |cells: &[i32]| {
            cells.len() <= 2
                && cells.iter().all(|&p| team.iter().any(|u| u.2 == p))
                && (cells.len() < 2 || cells[0] != cells[1])
        };
        if !holders(&self.extra_spots)
            || (!self.extra_spots.is_empty()
                && !has(StakeholderManagement)
                && !has(StakeholderManagementPlus))
            || self
                .extra_spots
                .iter()
                .any(|&p| Some(p) == choices.spotlight)
        {
            return Err("expected up to two distinct extra deployed manager spots");
        }
        if !holders(&self.running_wild)
            || (!self.running_wild.is_empty() && !has(RunningWild))
            || self.running_wild.iter().any(|&p| {
                !team.iter().enumerate().any(|(i, u)| {
                    u.2 == p
                        && (choices.feature.bits(u.0) & (1 << 10) != 0
                            || RULES.units[u.0].has(10)
                            || gear.get(i).is_some_and(|g| g.contains(&Gear::KdaEmblem)))
                        && gear.get(i).is_some_and(|g| !g.is_empty())
                })
            })
        {
            return Err("running_wild requires the observed temporary gear on K/DA recipients");
        }
        let mut seen = 0u32;
        for row in &self.units {
            let Some(i) = team.iter().position(|u| u.2 == row.cell) else {
                return Err("history refers to an empty cell");
            };
            let equipped = |g| gear.get(i).is_some_and(|v| v.contains(&g));
            let b = row.boosts;
            if b.health > 10000
                || b.health_pct > 300
                || b.armor_mr > 500
                || b.ad > 500
                || b.ap > 500
                || b.attack_speed > 500
                || b.regen > 50
            {
                return Err("consumable counters exceed the supported range");
            }
            if row.colors.len() > 45 || !row.colors.is_empty() && team[i].0 != 27 {
                return Err("recorded ring colors require key 27");
            }
            if seen & (1 << i) != 0
                || row
                    .hats
                    .is_some_and(|n| n > 1000 || !equipped(Gear::CappaJuice))
                || row.ribbon_kills > 0 && team[i].0 != 7
                || row
                    .spent_beats
                    .is_some_and(|n| team[i].0 != 92 || n > 50000)
                || row.sword_takedowns > 0 && team[i].0 != 48
                || row.fame.is_some() != row.quest_gold.is_some()
                || row.fame.is_some_and(|n| n > 175 || team[i].0 != 20)
                || row.fights > 0 && !has(NoScoutNoPivot)
                || row.cap_takedowns > 0 && !(has(DeadlierCaps) && equipped(Gear::Deathcap))
                || row.blade_takedowns > 0 && !(has(DeadlierBlades) && equipped(Gear::Deathblade))
                || row.heart_intervals > 0 && !(has(HeartOfSteel) && equipped(Gear::Steadfast))
                || row.cooking_grants > 0 && !has(CookingPot)
                || [
                    row.cap_takedowns,
                    row.blade_takedowns,
                    row.heart_intervals,
                    row.cooking_grants,
                    row.ribbon_kills,
                    row.sword_takedowns,
                ]
                .iter()
                .any(|&x| x > 1000)
            {
                return Err("invalid prior stacks, duplicate cell or missing holder item");
            }
            seen |= 1 << i;
        }
        Ok(())
    }
}
