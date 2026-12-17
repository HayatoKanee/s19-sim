//! Opt-in finite-season experiment. No I/O or rendering. Event streams are
//! disjoint from combat and policy, and all loot uses the shared card stock.
use super::*;
use crate::{
    combat::{Model, ResultData, StudyInputs},
    season::{
        armory::Kind,
        catalog::card,
        draft::carousel,
        economy::Hook,
        items::{grant, Holder},
        lobby::{Config, Offers, Profile},
        odds::{self, Bundle, Reward},
        quests,
    },
};
use seat::Side;

// Engineering guard against a policy that keeps acting forever. Rolls,
// rewards and armory choices share the same budget as shop and placement.
pub(super) const LIMIT: usize = 128;

// Snapshot once after round-start payouts. Purchases, sales and procs in
// the action loop cannot keep extending a policy's budget indefinitely.
pub(super) fn planning_limit(p: &Player) -> usize {
    let account = &p.career.as_ref().unwrap().account;
    let rolls = p.gold.max(0) as usize / 2 + account.free_rolls.max(0) as usize;
    let multiplier = if account.has(Hook::Ticket) { 2 } else { 1 };
    LIMIT.max(64 + rolls * multiplier)
}

pub(super) fn draft_action(n: usize) -> usize {
    if n < 8 {
        DRAFT + n
    } else {
        508 + n - 8
    }
}
pub(super) fn draft_slot(id: usize) -> usize {
    if id >= 508 {
        id - 508 + 8
    } else {
        id - DRAFT
    }
}

impl Game {
    pub fn season(seed: i64, mut config: Config) -> Result<Self, &'static str> {
        let draw = config.draw(seed)?;
        if config.profile == Profile::SharedOrbsV2 {
            crate::season::sampling::resolve_loot_rows(&mut config.loot_rows, seed, draw.as_ref())?;
        }
        if let Some(d) = &draw {
            config.encounter = Some(d.encounter);
            config.tiers = Some(d.tiers);
        }
        if config.collab.is_none() {
            config.collab =
                Some(Random::named(&format!("{seed}/collaboration")).below(quests::COLLABS.len()));
        }
        if config.encounter == Some(13) {
            config.gold_subscription =
                crate::season::encounters::gold(seed, &config.gold_subscription)
                    .map(Some)
                    .into();
        }
        let mut game = Self::init(seed, Some(config));
        for p in &mut game.players {
            p.career.as_mut().unwrap().sampling_tables = draw.is_some();
        }
        game.season_draw = draw;
        Ok(game)
    }
    /// For trace writers. Observations omit future stages and private choices.
    pub fn season_draw(&self) -> Option<&crate::season::sampling::Draw> {
        self.season_draw.as_ref()
    }
    /// Resolved base bundles for replay verification only. Never a policy input.
    pub(crate) fn shared_loot_rows(&self) -> Option<&[Option<u16>]> {
        self.profile
            .as_ref()
            .filter(|cfg| cfg.profile == Profile::SharedOrbsV2)
            .map(|cfg| cfg.loot_rows.as_slice())
    }
    pub(super) fn debut(&mut self) {
        let cfg = self.profile.as_ref().unwrap();
        let cost = match cfg.encounter {
            Some(2) => 2,
            Some(4) => 3,
            _ => 1,
        };
        let candidates = RULES
            .units
            .iter()
            .filter(|s| !s.gated && s.cost == cost)
            .map(|s| s.key)
            .collect();
        let stars = if cfg.encounter == Some(6) { 2 } else { 1 };
        for (p, k) in self
            .players
            .iter_mut()
            .zip(sample(candidates, 8, &mut self.encounters))
        {
            let c = p.career.as_mut().unwrap();
            c.starter = k;
            p.board.push(Piece(k, stars, 3, vec![]));
            c.board.push(Holder::default());
            self.stock[k] -= if stars == 2 { 3 } else { 1 };
            grant(&mut c.bag, 1 + c.loot.below(8) as u16);
            match cfg.encounter {
                Some(10) => {
                    for id in sample((50..=71).collect(), 3, &mut c.loot) {
                        grant(&mut c.bag, id);
                    }
                }
                Some(9) => c.offer_armory(Kind::Completed),
                Some(11) => {
                    c.offer_armory(Kind::Component);
                    c.offer_armory(Kind::Component);
                }
                _ => (),
            }
        }
        self.encounter_starters();
    }
    pub(super) fn season_draft(&mut self, stage: usize) {
        let cfg = self.profile.as_ref().unwrap();
        let row = cfg.draft_rows.get(stage - 2).copied().flatten();
        let c = carousel(stage, cfg.size(stage), row, &mut self.draft).unwrap();
        self.carousel_row = Some(c.row);
        self.offers = c
            .items
            .into_iter()
            .map(|k| (None, k as usize, 0, 0))
            .collect();
        self.queue.sort_by_key(|&i| {
            let p = &self.players[i];
            let c = p.career.as_ref().unwrap();
            (
                c.account.has(Hook::HardBargain),
                !c.account.has(Hook::FirstPick),
                p.hp,
            )
        });
    }
    pub(super) fn start_season_round(&mut self, stage: usize, n: usize) {
        let cfg = self.profile.as_ref().unwrap();
        let alive = self.live();
        let enrolled = alive
            .iter()
            .filter(|&&i| self.players[i].career.as_ref().unwrap().syndicate)
            .count();
        let all = enrolled == alive.len();
        let planning = self.kind() != "draft";
        let neutral = self.kind() != "pvp";
        for i in alive {
            let p = &mut self.players[i];
            if planning {
                p.cooking_round();
                p.bench_round(&mut self.stock);
            }
            p.encounter_round(cfg, stage, n);
            let c = p.career.as_mut().unwrap();
            c.stage = stage;
            c.selectors.neutral = neutral;
            if planning {
                c.series_round(stage, n);
                if n == 1 && matches!(stage, 3 | 4) && c.account.cards().contains(&190) {
                    c.pack_reward();
                }
                if n == 1 && c.code.card != 0 {
                    let len = crate::season::codes::variants(stage).len();
                    c.code
                        .begin(stage, c.code.card, c.rewards.below(len), p.level);
                }
                if n == 1 && matches!(stage, 3 | 4) && c.account.cards().contains(&285) {
                    let mut pay = crate::season::economy::Grant::default();
                    c.dice_reward(285, &mut pay);
                    p.gold += pay.gold;
                }
                if c.account.cards().contains(&120) {
                    p.gold += if all { 10 } else { enrolled as i32 }
                }
            }
            if (stage, n) == (3, 5) && cfg.encounter == Some(20) {
                grant(&mut c.bag, 144);
            }
            if (stage, n) == (3, 3) && cfg.encounter == Some(21) {
                for _ in 0..2 {
                    grant(&mut c.bag, 14 + c.loot.below(36) as u16);
                    grant(&mut c.bag, 140);
                }
            }
            if matches!((stage, n), (2, 1) | (3, 2) | (4, 2)) {
                c.next_tier = cfg.tier(stage + 1);
                let position = p.offer_position();
                let c = p.career.as_mut().unwrap();
                let fixed = c.plan.picks[stage - 2];
                c.offers = Offers::for_position(
                    stage,
                    fixed,
                    c.tier_bonus(cfg.tier(stage)),
                    c.account.cards(),
                    cfg.encounter,
                    Some(&position),
                    &mut c.cards,
                );
                if cfg.encounter == Some(7) && fixed.is_none() && !c.offers.visible.is_empty() {
                    c.offers.bonus_refresh = [true; 3];
                }
                if let Some(id) = fixed {
                    let allowed = card(id).unwrap().grant.is_none_or(|g| p.gold + g.gold >= 0)
                        && card(id).unwrap().eligible(stage, c.account.cards(), true);
                    if !allowed {
                        c.pending_rewards.push(format!("ineligible_pick:{id}"));
                        c.offers = Default::default();
                    }
                }
                p.upgrades = c
                    .offers
                    .visible
                    .iter()
                    .map(|&id| card(id).unwrap().key.clone())
                    .collect();
            }
        }
    }
    pub(super) fn season_reward(&mut self, i: usize, bundle: &Bundle) {
        use Reward::*;
        for (&kind, &n) in bundle {
            let p = &mut self.players[i];
            if kind == Gold {
                p.gold += i32::from(n);
                continue;
            }
            for _ in 0..n {
                let c = p.career.as_mut().unwrap();
                let id = match kind {
                    ComponentAnvil => {
                        c.offer_armory(Kind::Component);
                        continue;
                    }
                    CompletedAnvil => {
                        c.offer_armory(Kind::Completed);
                        continue;
                    }
                    ArtifactAnvil => {
                        c.offer_armory(Kind::Artifact);
                        continue;
                    }
                    Component => 1 + c.loot.below(8) as u16,
                    Spatula => 9,
                    Pan => 10,
                    Crown => 11,
                    Gloves => 40,
                    RadiantGloves => 130,
                    Reforger => 140,
                    Remover => 141,
                    RadiantChest => 144,
                    LesserDuplicator => 146,
                    Duplicator => 147,
                    Masterwork => 148,
                    Radiant => 104 + c.loot.below(36) as u16,
                    Tier1 | Tier2 | Tier3 | Tier4 | Tier5 => {
                        let tier = 1 + [Tier1, Tier2, Tier3, Tier4, Tier5]
                            .iter()
                            .position(|&x| x == kind)
                            .unwrap() as i32;
                        let pool = RULES
                            .units
                            .iter()
                            .filter(|u| {
                                u.cost == tier
                                    && (!u.gated || p.unlocked[u.key])
                                    && self.stock[u.key] > 0
                            })
                            .map(|u| u.key)
                            .collect::<Vec<_>>();
                        if !pool.is_empty() && p.bench.len() < 9 {
                            let k = pool[c.loot.below(pool.len())];
                            self.stock[k] -= 1;
                            p.receive(k);
                        } else {
                            c.draws.push(super::rewards::Draw::Tier(tier));
                        }
                        continue;
                    }
                    _ => {
                        c.pending_rewards.push(
                            serde_json::to_value(kind)
                                .unwrap()
                                .as_str()
                                .unwrap()
                                .to_string(),
                        );
                        continue;
                    }
                };
                grant(&mut c.bag, id);
            }
        }
    }
    pub(super) fn after_season_round(&mut self, stage: usize, n: usize) {
        let cfg = self.profile.as_ref().unwrap();
        let row = cfg.loot_rows.get(stage - 1).copied().flatten();
        // Only the original profile may spend a seat draw choosing the bundle.
        // Both profiles open the selected orbs on that seat's personal stream.
        let per_seat =
            cfg.profile == Profile::PerSeatV1 && (stage <= 2 || self.season_draw.is_some());
        let pay_base = matches!((stage, n), (1, 4) | (2..=4, 7)) && (row.is_some() || per_seat);
        let beat = cfg.beat_drop_row;
        let eliminated = self.placements.iter().filter(|&&x| x != 0).count();
        for i in self.live() {
            let p = &mut self.players[i];
            let c = p.career.as_mut().unwrap();
            p.gold += c.account.eliminations(eliminated);
            let mut grants = Bundle::new();
            if pay_base {
                let selected = row.or_else(|| {
                    self.season_draw.as_ref().and_then(|d| {
                        crate::season::sampling::loot_row(stage, d.high_stages, &mut c.loot)
                    })
                });
                let a = odds::loot(stage, selected, &mut c.loot).unwrap();
                grants.clone_from(&a.rewards);
                let mut pay = crate::season::economy::Grant::default();
                c.bonus_grey(a.opened.len(), 0, &mut pay);
                p.gold += pay.gold;
                c.capture_loot.push(a);
            }
            c.fights += 1;
            if c.encounter == Some(8) && p.hp <= 40 && !c.encounters_claimed {
                c.encounters_claimed = true;
                let chosen = beat.or_else(|| {
                    self.season_draw
                        .as_ref()
                        .map(|_| crate::season::sampling::beat_row(&mut c.loot))
                });
                if let Some(k) = chosen {
                    c.beat_row = Some(k);
                    for (&v, &m) in &odds::table("beat_drop")
                        .unwrap()
                        .observed(k)
                        .unwrap()
                        .bundle
                    {
                        if matches!((k, v), (59, Reward::Tier5) | (65, Reward::Tier4)) {
                            c.draws.push(super::rewards::Draw::distinct(
                                if k == 59 { 5 } else { 4 },
                                m as u8,
                            ));
                        } else {
                            *grants.entry(v).or_default() += m;
                        }
                    }
                } else {
                    c.pending_rewards.push("beat_drop".into());
                }
            }
            if c.encounter == Some(24) && c.fights.is_multiple_of(2) {
                let k = c.starter;
                if self.stock[k] > 0 && p.bench.len() < 9 {
                    self.stock[k] -= 1;
                    p.receive(k);
                } else {
                    c.draws.push(super::rewards::Draw::Specific(k));
                }
            }
            self.players[i].performance_rewards();
            self.season_reward(i, &grants);
            self.players[i].distribute(&mut self.stock);
        }
    }
    pub(super) fn season_snapshots(&mut self) -> [Side; 8] {
        std::array::from_fn(|i| {
            if self.placements[i] == 0 {
                self.players[i].season_lineup()
            } else {
                Side::default()
            }
        })
    }
}

pub(super) fn simulate(
    b: &Battle<'_>,
    rng: &mut Random,
    capture: Capture,
    snapshots: Option<&[Side; 8]>,
    left: usize,
    right: Option<usize>,
    npc: &Side,
) -> (ResultData, Option<crate::combat::Ledger>) {
    let Some(s) = snapshots else {
        if capture == Capture::Review {
            return b.review(rng, Model::ClientV4, Default::default());
        }
        return (b.run(rng, capture == Capture::Frames), None);
    };
    let p = [&s[left], right.map_or(npc, |j| &s[j])];
    let input = StudyInputs {
        gear: p.map(|a| a.gear.as_slice()),
        augments: p.map(|a| a.tags.as_slice()),
        history: p.map(|a| Some(&a.history)),
        gambler_gold: p.map(|a| a.wallet.as_slice()),
        instruments: p.map(|a| a.cover),
        choices: p.map(|a| a.choices),
        ..Default::default()
    };
    match capture {
        Capture::Review => b.review(rng, Model::Calibrated, input),
        Capture::Frames => (b.measure(rng, Model::Calibrated, input).0, None),
        _ => (b.resolve_opening(rng, Model::Calibrated, input), None),
    }
}
