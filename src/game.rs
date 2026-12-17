//! Eight-seat client v4. Headless runs consume the same draws as traced runs.
use crate::{
    combat::Battle,
    rng::Random,
    rules::{Piece, PVE, PVP, RULES},
};
use serde::Serialize;
use serde_json::{json, Value};
mod bench;
mod choices;
mod dummies;
mod encounters;
mod holders;
mod instruments;
mod market;
mod milestones;
mod offers;
mod payments;
mod player;
mod policy;
mod prizes;
mod rewards;
mod season;
#[cfg(test)]
mod season_tests;
mod seat;
mod series;
mod special_shop;
mod tacticians;
mod transform;
mod windfalls;
use crate::season::lobby::Config;
use player::{Player, DRAFT, LIMIT};
pub use policy::Policy;
type Offer = (Option<usize>, usize, i32, i32);
const LAST: usize = 51;
const PERKS: [&str; 7] = [
    "grant", "study", "savings", "armor", "vigor", "focus", "haste",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Capture {
    None,
    Compact,
    Frames,
    /// Extra numeric diagnostics for verified reviews, outside the recorded trace.
    Review,
}
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub placements: [usize; 8],
    pub decisions: usize,
    pub rounds: usize,
    pub capped: usize,
}
pub struct Game {
    profile: Option<Config>,
    season_draw: Option<crate::season::sampling::Draw>,
    carousel_row: Option<u16>,
    players: [Player; 8],
    stock: [i32; 94],
    placements: [usize; 8],
    index: usize,
    decisions: usize,
    capped: usize,
    queue: Vec<usize>,
    offers: Vec<Offer>,
    neutral: Vec<Piece>,
    draft: Random,
    encounters: Random,
    order: Random,
    pairs: Random,
    battles: Random,
    ties: Random,
}
fn sample<T>(mut pool: Vec<T>, count: usize, rng: &mut Random) -> Vec<T> {
    (0..count)
        .map(|_| pool.swap_remove(rng.below(pool.len())))
        .collect()
}
impl Game {
    pub fn new(seed: i64) -> Self {
        Self::init(seed, None)
    }
    fn init(seed: i64, profile: Option<Config>) -> Self {
        let stream = |k: &str| Random::named(&format!("{seed}/{k}"));
        let mut g = Self {
            players: std::array::from_fn(|i| {
                let mut p = Player::new(seed, i);
                if let Some(cfg) = &profile {
                    p.career = Some(Box::new(seat::Seat::new(
                        seed,
                        i,
                        cfg.plan(i),
                        cfg.collab.unwrap(),
                        cfg.encounter,
                    )));
                }
                p
            }),
            profile,
            season_draw: None,
            carousel_row: None,
            stock: std::array::from_fn(|k| RULES.units[k].supply),
            placements: [0; 8],
            index: 0,
            decisions: 0,
            capped: 0,
            queue: vec![],
            offers: vec![],
            neutral: vec![],
            draft: stream("shared-draft"),
            encounters: stream("encounters"),
            order: stream("order"),
            pairs: stream("pairs"),
            battles: stream("battles"),
            ties: stream("ties"),
        };
        g.prepare();
        g
    }
    pub fn round(&self) -> (usize, usize) {
        if self.index < 4 {
            (1, self.index + 1)
        } else {
            (2 + (self.index - 4) / 7, 1 + (self.index - 4) % 7)
        }
    }
    fn kind(&self) -> &'static str {
        match self.round() {
            (1, 1) if self.profile.is_some() => "encounter",
            (1, 1) => "draft",
            (1, _) | (_, 7) => "pve",
            (_, 4) => "draft",
            _ => "pvp",
        }
    }
    fn live(&self) -> Vec<usize> {
        (0..8).filter(|&i| self.placements[i] == 0).collect()
    }
    pub fn ready(&self) -> Vec<usize> {
        if let Some(&i) = self.queue.first() {
            return vec![i];
        }
        (0..8)
            .filter(|&i| self.placements[i] == 0 && self.players[i].remaining > 0)
            .collect()
    }
    pub fn legal(&self, i: usize) -> Vec<usize> {
        if i >= 8 || self.placements[i] != 0 || self.players[i].remaining == 0 {
            return vec![];
        }
        if let Some(&first) = self.queue.first() {
            return if first == i {
                if self.players[i]
                    .career
                    .as_ref()
                    .is_some_and(|c| c.account.has(crate::season::economy::Hook::HardBargain))
                {
                    vec![DRAFT]
                } else {
                    (0..self.offers.len()).map(season::draft_action).collect()
                }
            } else {
                vec![]
            };
        }
        let p = &self.players[i];
        let mut ids = p.legal();
        if let Some(c) = &p.career {
            ids.retain(|&action| {
                if !(seat::USE_ITEM..seat::EXTRA_MOVE).contains(&action) {
                    return true;
                }
                let id = c.bag[(action - seat::USE_ITEM) / seat::WIDTH];
                !matches!(id, 145..=147)
                    || self.stock[p.board[(action - seat::USE_ITEM) % seat::WIDTH].0] > 0
            });
        }
        ids
    }
    pub fn done(&self) -> bool {
        !self.placements.contains(&0)
    }
    pub fn outcome(&self) -> Option<Outcome> {
        self.done().then_some(Outcome {
            placements: self.placements,
            decisions: self.decisions,
            rounds: self.index + 1,
            capped: self.capped,
        })
    }
    fn prepare(&mut self) {
        let (stage, number) = self.round();
        self.neutral.clear();
        self.carousel_row = None;
        if self.kind() == "encounter" {
            self.debut();
            return;
        }
        let starters = || {
            (0..15)
                .filter(|&k| !RULES.units[k].gated)
                .collect::<Vec<_>>()
        };
        let live = self.live();
        if self.kind() == "draft" {
            self.queue = live.clone();
            self.draft.shuffle(&mut self.queue);
            self.queue.sort_by_key(|&i| self.players[i].hp);
            if self.profile.is_some() {
                self.season_draft(stage);
                return;
            }
            let n = live.len();
            let keys = if stage == 1 {
                sample(starters(), n, &mut self.draft)
                    .into_iter()
                    .map(Some)
                    .collect()
            } else {
                vec![None; n]
            };
            let mut parts = [0, 1, 2, 3, 0, 1, 2, 3];
            self.draft.shuffle(&mut parts);
            self.offers = keys
                .into_iter()
                .enumerate()
                .map(|(i, k)| {
                    (
                        k,
                        parts[i],
                        if k.is_none() && i % 2 == 1 { 2 } else { 0 },
                        if k.is_none() && i % 2 == 0 { 2 } else { 0 },
                    )
                })
                .collect();
        } else if self.kind() == "pve" {
            let count = if stage == 1 { number } else { stage + 1 };
            for (i, k) in sample(starters(), count, &mut self.encounters)
                .into_iter()
                .enumerate()
            {
                self.neutral.push(Piece(
                    k,
                    1 + usize::from(stage >= 4 && i < stage - 2),
                    [3, 5, 23, 1, 25, 10, 21, 26, 16][i],
                    vec![],
                ))
            }
        }
        if self.profile.is_none() && matches!((stage, number), (2, 1) | (3, 2) | (4, 2)) {
            for i in live {
                let p = &mut self.players[i];
                let options = PERKS
                    .into_iter()
                    .filter(|&s| !p.perks.iter().any(|k| k == s))
                    .map(String::from)
                    .collect();
                p.upgrades = sample(options, 3, &mut p.choice)
            }
        }
    }
    fn next_round(&mut self) {
        self.index += 1;
        self.prepare();
        let (stage, number) = self.round();
        let mut refresh = vec![];
        let draft = self.kind() == "draft";
        for i in self.live() {
            let p = &mut self.players[i];
            p.remaining = if let Some(c) = &mut p.career {
                c.rolled = false;
                season::LIMIT
            } else {
                LIMIT
            };
            if draft || stage == 1 && number == 2 {
                continue;
            }
            if stage == 1 {
                p.gold += 2;
                p.xp(2)
            } else {
                p.income((stage, number))
            }
            if !p.locked {
                refresh.push(i)
            }
            p.locked = false;
        }
        self.refresh(&mut refresh);
        if self.profile.is_some() {
            self.start_season_round(stage, number);
            for i in self.live() {
                let p = &mut self.players[i];
                p.distribute(&mut self.stock);
                p.planning_rewards();
                p.remaining = season::planning_limit(p);
            }
        }
    }
    pub fn observation(&self, i: usize) -> Value {
        let p = &self.players[i];
        let (s, n) = self.round();
        let opponents = self
            .live()
            .into_iter()
            .filter(|&k| k != i)
            .map(|k| {
                let a = &self.players[k];
                (k, a.hp, a.level, &a.board)
            })
            .collect::<Vec<_>>();
        let mut view = json!({
            "seat": i, "round": format!("{s}-{n}"), "hp": p.hp,
            "level": p.level, "xp": p.xp, "gold": p.gold, "streak": p.streak,
            "board": p.board, "bench": p.bench, "shop": p.shop, "locked": p.locked,
            "unlocked": (0..94).filter(|&k|p.unlocked[k]).collect::<Vec<_>>(),
            "pending": p.pending, "early_rolls": p.rolls, "interest_with_65": p.interest,
            "damage_with_65": p.damage, "high_level_streak": p.high,
            "opponents": opponents, "remaining": p.remaining, "legal": self.legal(i),
            "bag": p.bag, "progress": p.progress,
            "phase": {
                "kind": self.kind(), "offers": self.offers,
                "upgrades": p.upgrades, "perks": p.perks
            }
        });
        if let Some(c) = &p.career {
            view["season"] = json!(c);
            let gear = p.named_items().unwrap();
            let placement = crate::season::beach::placement(&p.board, &gear, c.instrument_cells);
            view["phase"]["instrument_tiles"] = json!(placement.cells);
            view["phase"]["carousel_row"] = json!(self.carousel_row);
        }
        view
    }
    /// Actions must be supplied in ready-seat order. Validate before committing any.
    pub fn step(&mut self, actions: &[usize], capture: Capture) -> Result<Option<Value>, String> {
        let ready = self.ready();
        if ready.is_empty() || ready.len() != actions.len() {
            return Err("expected one action per ready seat".into());
        }
        for (&i, &id) in ready.iter().zip(actions) {
            if !self.legal(i).contains(&id) {
                return Err(format!("illegal action {id} for seat {i}"));
            }
        }
        let trace = capture != Capture::None;
        let mut samples = vec![];
        let mut rolling = vec![];
        let mut fights = vec![];
        if trace {
            for (&i, &id) in ready.iter().zip(actions) {
                samples.push(json!({"action":id,"observation":self.observation(i)}))
            }
        }
        for (i, &id) in ready.into_iter().zip(actions) {
            let p = &mut self.players[i];
            self.decisions += 1;
            p.remaining -= 1;
            self.capped += usize::from(p.remaining == 0 && id != 0);
            if !self.queue.is_empty() {
                self.queue.remove(0);
                let (key, part, gold, xp) = self.offers.remove(season::draft_slot(id));
                if let Some(k) = key {
                    p.board.push(Piece(k, 1, 3, vec![]));
                    self.stock[k] -= 1
                }
                if let Some(c) = &mut p.career {
                    crate::season::items::grant(&mut c.bag, part as u16);
                    if c.account.has(crate::season::economy::Hook::HardBargain) {
                        p.hp += 6;
                        p.gold += 8;
                    }
                    if c.encounter == Some(19) && c.stage <= 3 {
                        let component = 1 + c.loot.below(8) as u16;
                        crate::season::items::grant(&mut c.bag, component);
                        crate::season::items::grant(&mut c.bag, 154);
                    }
                } else {
                    p.bag.push(part);
                }
                p.gold += gold;
                p.xp(xp);
                p.remaining = 0;
            } else {
                let before = p.level;
                p.act(id, &mut self.stock);
                if p.career.is_some() && id != 0 {
                    p.code_step(id, before);
                    p.distribute(&mut self.stock);
                    p.planning_rewards();
                }
                if id == 1 {
                    rolling.push(i)
                }
            }
        }
        self.refresh(&mut rolling);
        if self.round() < (2, 4) {
            for i in rolling {
                let p = &mut self.players[i];
                p.rolls += 1;
                if p.rolls >= 4 {
                    p.unlock(31)
                }
            }
        }
        let mut settlement = None;
        if self.ready().is_empty() {
            let closing = trace.then(|| {
                self.live()
                    .into_iter()
                    .map(|i| (i, self.players[i].hp, self.players[i].gold))
                    .collect::<Vec<_>>()
            });
            self.advance(capture, &mut fights);
            if let Some(rows) = closing {
                settlement = Some(
                    rows.into_iter()
                        .map(|(i, hp, gold)| {
                            let p = &self.players[i];
                            json!({
                                "seat": i, "hp": p.hp, "lost": hp-p.hp,
                                "gold": p.gold, "income": p.gold-gold, "rank": self.placements[i],
                                "streak": p.streak, "level": p.level, "xp": p.xp
                            })
                        })
                        .collect::<Vec<_>>(),
                );
            }
        }
        if !trace {
            return Ok(None);
        }
        let mut row = json!({"samples":samples,"fights":fights});
        if let Some(s) = settlement {
            row["settlement"] = Value::Array(s)
        }
        Ok(Some(row))
    }
    fn advance(&mut self, capture: Capture, fights: &mut Vec<Value>) {
        if matches!(self.kind(), "draft" | "encounter") {
            self.offers.clear();
            self.next_round();
            return;
        }
        let mut lineup = self.live();
        for &i in &lineup {
            if self.players[i]
                .career
                .as_ref()
                .is_some_and(|c| !c.four_shop.is_empty())
            {
                self.players[i].settle_fours(special_shop::SKIP, &mut self.stock);
            }
            self.players[i].deployment()
        }
        let n = lineup.len();
        let stage = self.round().0;
        let mut pairs = vec![];
        if self.kind() == "pvp" {
            if self.profile.is_some() {
                for &i in &lineup {
                    self.players[i].shop_reward();
                }
            }
            self.pairs.shuffle(&mut lineup);
            for pair in lineup.as_chunks::<2>().0 {
                pairs.push((pair[0], Some(pair[1]), false))
            }
            if !n.is_multiple_of(2) {
                pairs.push((lineup[n - 1], Some(lineup[self.pairs.below(n - 1)]), true))
            }
        } else {
            pairs.extend(lineup.iter().map(|&i| (i, None, false)))
        }
        let mut npc = seat::Side::default();
        let mut observed_panel = false;
        if let Some(cfg) = self
            .profile
            .as_ref()
            .filter(|p| p.encounter == Some(25) && self.kind() == "pve")
        {
            let r = self.round().1;
            let wave = if stage == 1 { r - 2 } else { stage + 1 };
            observed_panel = cfg.scuttle_waves.get(wave).is_some_and(|p| !p.is_empty());
            npc.history.dummies =
                crate::season::scuttle::wave(stage, r, &cfg.scuttle_waves, &self.neutral);
            self.neutral.clear();
        }
        let snapshots = self.profile.is_some().then(|| self.season_snapshots());
        let opening_hp = self.players.each_ref().map(|p| p.hp);
        for (i, other, ghost) in pairs {
            let a = &self.players[i];
            let split = a.board.len();
            let (right, perks, scale, loss) = match other {
                Some(j) => (
                    &self.players[j].board,
                    self.players[j].perks.as_slice(),
                    100,
                    PVP[stage],
                ),
                None => (
                    &self.neutral,
                    &[][..],
                    if stage == 1 {
                        20
                    } else {
                        30 + 10 * stage as i32
                    },
                    PVE[stage],
                ),
            };
            let battle = Battle {
                left: &a.board,
                right,
                stage,
                perks: [&a.perks, perks],
                scale,
                loss,
            };
            let (result, review) = season::simulate(
                &battle,
                &mut self.battles,
                capture,
                snapshots.as_ref(),
                i,
                other,
                &npc,
            );
            if capture != Capture::None {
                let summary = |board: &[Piece], offset: usize| {
                    board
                        .iter()
                        .enumerate()
                        .map(|(k, p)| {
                            let (hp, d) = result.summary[k + offset];
                            (p.clone(), hp, d)
                        })
                        .collect::<Vec<_>>()
                };
                let mut fight = json!([
                    i,
                    other.map_or(-1, |j| j as i32),
                    ghost,
                    result.signed,
                    [
                        result.ticks,
                        summary(&a.board, 0),
                        summary(right, split),
                        result.frames,
                        result.draw_loss
                    ]
                ]);
                if self.profile.is_some() && !result.summons.is_empty() {
                    // Optional final field keeps the legacy tuple and all
                    // ordinary indices intact. Frames include these actors.
                    fight.as_array_mut().unwrap().push(json!(result.summons));
                }
                if let Some(ledger) = review {
                    let gear = snapshots
                        .as_ref()
                        .map(|s| [&s[i].gear, &other.map_or(&npc, |j| &s[j]).gear]);
                    fight.as_array_mut().unwrap().push(json!({
                        "attacks":ledger.attacks,"casts":ledger.casts,"damage":ledger.damage,
                        "maxima":ledger.maxima,"gear":gear
                    }));
                }
                fights.push(fight);
            }
            if let Some(j) = other {
                if self.profile.is_some() {
                    let len = right.len();
                    self.queue_recruits(i, j, result.counters[0].recruit_slots);
                    if !ghost {
                        self.queue_recruits(j, i, result.counters[1].recruit_slots);
                    }
                    self.players[i].settle_career(
                        &result,
                        false,
                        split,
                        len,
                        opening_hp[i] < opening_hp[j],
                    );
                    if !ghost {
                        self.players[j].settle_career(
                            &result,
                            true,
                            split,
                            split,
                            opening_hp[j] < opening_hp[i],
                        );
                    }
                }
                self.players[i].pvp(&result, false, split);
                if !ghost {
                    self.players[j].pvp(&result, true, split)
                }
            } else if !npc.history.dummies.is_empty() {
                self.scuttle_loot(i, &result, observed_panel);
            } else if result.signed > 0 {
                self.players[i].gold += if stage == 1 { 1 } else { 2 }
            } else if stage > 1 {
                self.players[i].hp += result.signed - result.draw_loss
            }
            if self.profile.is_some() {
                if let Some(j) = other.filter(|_| !ghost) {
                    self.syndicate_match(i, j)
                }
                let mut settle = |seat: usize, index: usize, offset: usize, won: Option<bool>| {
                    let p = &mut self.players[seat];
                    let dead = p
                        .career
                        .as_ref()
                        .unwrap()
                        .board
                        .iter()
                        .enumerate()
                        .filter(|(n, h)| h.items.is_empty() && result.summary[offset + n].0 == 0)
                        .count() as u32;
                    if won.is_some() {
                        p.trait_prizes();
                    }
                    p.challenge_rewards(&result, offset, index == 1, won.is_some(), ghost);
                    p.gold += p
                        .career
                        .as_mut()
                        .unwrap()
                        .tactician_rewards(&result, index, offset);
                    p.artifact_rewards(&result, offset);
                    p.gift_battle(result.counters[index], won, dead);
                    // Win and artifact grants are in the wallet. The next
                    // planning income and pending stage loot are not.
                    p.combat_end_gold();
                };
                settle(i, 0, 0, other.map(|_| result.signed > 0));
                if let Some(j) = other.filter(|_| !ghost) {
                    settle(j, 1, split, Some(result.signed < 0));
                }
            }
        }
        self.ties.shuffle(&mut lineup);
        lineup.sort_by_key(|&i| self.players[i].hp);
        for (k, i) in lineup.into_iter().enumerate() {
            if self.players[i].hp > 0
                && n - k > 1
                && self.index < LAST + usize::from(self.profile.is_some())
            {
                break;
            }
            self.placements[i] = n - k;
            self.release(i, true)
        }
        if !self.done() {
            if self.profile.is_some() {
                self.after_season_round(stage, self.round().1);
            }
            self.next_round()
        }
    }
    pub fn play(&mut self, policy: Policy) -> Outcome {
        while !self.done() {
            let actions = self
                .ready()
                .into_iter()
                .map(|i| self.choose(i, policy))
                .collect::<Vec<_>>();
            self.step(&actions, Capture::None)
                .expect("policy returned invalid action");
        }
        self.outcome().unwrap()
    }
}
