//! Optional per-seat state. Owned item and quest records move with the unit,
//! not with a hex or the current position in the deployment array.
use super::{Piece, Player, RULES};
use crate::{
    combat::{
        Augment, AugmentHistory, Gear, HolderHistory, InstrumentCoverage, Model, OpeningChoices,
        ResultData, Selection,
    },
    rng::Random,
    season::{
        catalog::card,
        economy::{Account, Grant, Hook, Income},
        items::{self, Holder},
        lobby::{Offers, Plan},
        quests::{self, Quests},
    },
    study::lineup,
};
use serde::Serialize;

pub(super) const PICK_ITEM: usize = 520;
pub(super) const BUY_INSTRUMENT: usize = 513;
pub(super) const CHANGE_CARD: usize = 514;
pub(super) const USE_ITEM: usize = 1000;
pub(super) const WIDTH: usize = 28;
pub(super) const EXTRA_MOVE: usize = 20000;
pub(super) fn move_start(i: usize) -> usize {
    if i < 10 {
        super::player::MOVE + 28 * i
    } else {
        EXTRA_MOVE + 28 * (i - 10)
    }
}
pub(super) fn swap_action(b: usize, i: usize) -> usize {
    if i < 10 {
        47 + 10 * b + i
    } else {
        640 + b * 18 + (i - 10)
    }
}

#[derive(Serialize)]
pub(super) struct Seat {
    pub tracks: Vec<crate::season::schedule::Track>,
    pub components: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared_trait: Option<u8>,
    pub instrument_cells: [Option<i32>; 2],
    pub echo: Option<(u16, u8)>,
    pub armory: crate::season::armory::Armory,
    pub draws: Vec<super::rewards::Draw>,
    pub rolled: bool,
    pub five_paid: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub four_shop: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_hand: Option<crate::season::hands::Result>,
    #[serde(skip)]
    pub hand_rng: Random,
    #[serde(skip)]
    pub tactician_rng: Random,
    pub tactician_gold: [u16; 3],
    pub contract_due: usize,
    pub three_stars: u16,
    pub fan_tier: u8,
    pub syndicate: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_shift: Option<crate::season::requirements::Shift>,
    #[serde(skip)]
    pub next_tier: Option<crate::season::catalog::Tier>,
    pub account: Account,
    pub quests: Quests,
    pub prizes: crate::season::payouts::Milestones,
    #[serde(skip)]
    pub(super) prize_rng: Random,
    #[serde(skip)]
    pub(super) ionic_members: usize,
    #[serde(skip)]
    pub(super) qualifying_traits: usize,
    #[serde(skip)]
    pub(super) choreographers: usize,
    pub collab: usize,
    pub encounter: Option<u16>,
    pub offers: Offers,
    pub bag: Vec<u16>,
    pub board: Vec<Holder>,
    pub bench: Vec<Holder>,
    pub last_income: Income,
    pub pending_rewards: Vec<String>,
    pub windfalls: super::windfalls::Record,
    #[serde(skip)]
    pub sampling_tables: bool,
    pub tours: crate::season::tours::Tours,
    pub selectors: super::choices::Selectors,
    pub spotlights: [i32; 3],
    pub management_gold: i32,
    pub code: crate::season::codes::Code,
    pub transformed: Vec<(i32, usize, usize)>,
    pub converted_hp: i32,
    pub solo_left: u8,
    pub overflow: Vec<(Piece, Holder)>,
    pub capture_loot: Vec<crate::season::odds::Loot>,
    pub encounters_claimed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beat_row: Option<u16>,
    pub scuttles: Vec<crate::season::scuttle::Payout>,
    pub attraction: Option<(usize, u16)>,
    pub subscription_paid: i32,
    pub attraction_ready: bool,
    pub stage: usize,
    pub fights: usize,
    pub starter: usize,
    #[serde(skip)]
    pub plan: Plan,
    #[serde(skip)]
    pub cards: Random,
    #[serde(skip)]
    pub market: Random,
    #[serde(skip)]
    pub loot: Random,
    #[serde(skip)]
    pub items: Random,
    #[serde(skip)]
    pub(super) rewards: Random,
    #[serde(skip)]
    active: u32,
    #[serde(skip)]
    pub(super) true_members: usize,
}
impl Seat {
    pub fn new(seed: i64, seat: usize, plan: Plan, collab: usize, encounter: Option<u16>) -> Self {
        let stream = |tag: &str| Random::named(&format!("{seed}/season/{seat}/{tag}"));
        // In an unrecorded season choose fixed, distinct tiles from a
        // separate stream. Never infer tiles from which units occupy them.
        let mut free: Vec<i32> = (0..28)
            .filter(|p| Some(*p) != plan.spotlight && !plan.extra_spots.contains(p))
            .collect();
        stream("spotlights").shuffle(&mut free);
        let spotlights = std::array::from_fn(|i| {
            let recorded = if i == 0 {
                plan.spotlight
            } else {
                plan.extra_spots.get(i - 1).copied()
            };
            recorded.unwrap_or_else(|| free.pop().unwrap())
        });
        Self {
            spotlights,
            management_gold: 0,
            tracks: vec![],
            components: 0,
            shared_trait: None,
            instrument_cells: std::array::from_fn(|i| plan.instruments.get(i).copied()),
            echo: None,
            armory: Default::default(),
            draws: vec![],
            rolled: false,
            five_paid: false,
            four_shop: vec![],
            last_hand: None,
            hand_rng: stream("shop-hands"),
            tactician_rng: stream("tacticians"),
            tactician_gold: [0; 3],
            contract_due: 0,
            three_stars: 0,
            fan_tier: 0,
            syndicate: false,
            next_shift: None,
            next_tier: None,
            account: Account::default(),
            prizes: Default::default(),
            prize_rng: stream("trait-prizes"),
            ionic_members: 0,
            qualifying_traits: 0,
            choreographers: 0,
            quests: Quests {
                b_side: plan.b_side,
                ..Default::default()
            },
            collab,
            encounter,
            offers: Offers::default(),
            bag: vec![],
            board: vec![],
            bench: vec![],
            last_income: Default::default(),
            pending_rewards: vec![],
            capture_loot: vec![],
            windfalls: Default::default(),
            sampling_tables: false,
            selectors: Default::default(),
            tours: Default::default(),
            code: Default::default(),
            transformed: vec![],
            converted_hp: 0,
            solo_left: 0,
            overflow: vec![],
            encounters_claimed: false,
            beat_row: None,
            scuttles: vec![],
            attraction: None,
            subscription_paid: 0,
            attraction_ready: false,
            stage: 1,
            fights: 0,
            starter: 0,
            plan,
            cards: stream("cards"),
            market: stream("instruments"),
            loot: stream("loot"),
            items: stream("items"),
            rewards: stream("rewards"),
            active: 0,
            true_members: 0,
        }
    }
    pub fn sell_items(&mut self, old: Vec<u16>) {
        let salvage = self.account.cards().iter().any(|id| matches!(id, 32 | 33));
        for item in old {
            if salvage && (14..=49).contains(&item) {
                self.bag.extend(items::item(item).unwrap().recipe.unwrap());
            } else {
                items::grant(&mut self.bag, item)
            }
        }
    }
    pub fn on_move(&mut self, id: usize) {
        match id {
            9..=27 => {
                let v = if id < 19 {
                    self.board.remove(id - 9)
                } else {
                    self.bench.remove(id - 19)
                };
                self.sell_items(v.items);
                if v.boosts.contract {
                    self.bag.push(149);
                }
            }
            28..=36 => self.board.push(self.bench.remove(id - 28)),
            37..=46 => {
                let mut h = self.board.remove(id - 37);
                h.withdraw(&mut self.bag);
                self.bench.push(h);
            }
            47..=136 => {
                let h = &mut self.board[(id - 47) % 10];
                h.withdraw(&mut self.bag);
                std::mem::swap(h, &mut self.bench[(id - 47) / 10]);
            }
            _ => (),
        }
    }
    pub fn choices(&self, team: &[Piece], gear: &[Vec<Gear>], level: usize) -> OpeningChoices {
        let model = Model::Calibrated;
        let feature = self.feature(team);
        let c = feature.grouped(team, gear, model);
        let guest = feature == crate::combat::Band::Heartsteel;
        let first = self.plan.bias[0].or(self.selectors.bias[0]);
        let second = self.plan.bias[1].or(self.selectors.bias[1]);
        let deployed = |k: &usize| {
            team.iter()
                .enumerate()
                .filter(|(i, p)| {
                    p.0 == *k
                        && (RULES.units[*k].has(6)
                            || gear[*i].contains(&Gear::Heartsteel)
                            || *k == 93 && guest)
                })
                .count()
                == 1
                && team.iter().filter(|p| p.0 == *k).count() == 1
        };
        let first = first.filter(|k| c[6] >= 3 && deployed(k));
        let second = second.filter(|k| first.is_some() && c[6] >= 5 && deployed(k));
        let selected = Selection {
            first,
            second,
            band: &self.quests.band,
            big_solo: first.is_some() && self.account.cards().contains(&280),
            ..Default::default()
        };
        let spot =
            Some(self.spotlights[0]).filter(|&p| c[24] >= 2 && team.iter().any(|u| u.2 == p));
        selected
            .checked_with_band(team, gear, model, Some(feature))
            .unwrap()
            .modifiers(team, gear, model, level as u8, spot)
            .unwrap()
            .with_collab(Some(self.collab), model)
            .unwrap()
            .with_true_side(team, gear, model, (c[7] >= 3).then_some(self.quests.b_side))
            .unwrap()
    }
}

#[derive(Default)]
pub(super) struct Side {
    pub gear: Vec<Vec<Gear>>,
    pub tags: Vec<Augment>,
    pub history: AugmentHistory,
    pub cover: InstrumentCoverage,
    pub choices: OpeningChoices,
    pub wallet: Vec<u8>,
}

impl Player {
    pub(super) fn squad_limit(&self) -> usize {
        self.career.as_deref().map_or(self.level, |c| {
            if c.solo_left > 0 {
                return 1;
            }
            (self.level + c.tactician_slots()).min(28)
        })
    }
    pub(super) fn apply_grant(&mut self, g: Grant) {
        self.gold += g.gold;
        self.hp += g.health;
        if let Some(c) = &mut self.career {
            c.account.free_rolls += g.rolls;
        }
        if g.xp > 0 {
            self.xp(g.xp);
        }
    }
    pub(super) fn named_items(&self) -> Option<Vec<Vec<Gear>>> {
        self.career.as_ref().map(|s| {
            s.board
                .iter()
                .map(|h| {
                    h.items
                        .iter()
                        .filter_map(|&k| items::item(k)?.gear)
                        .collect()
                })
                .collect()
        })
    }
    pub(super) fn season_lineup(&mut self) -> Side {
        let c = self.career.as_mut().unwrap();
        debug_assert_eq!(c.board.len(), self.board.len());
        let mut gear = c.loadouts(&self.board);
        let running_wild = c.run_wild(&self.board, &mut gear);
        let choices = c.choices(&self.board, &gear, self.level);
        let groups = choices
            .feature
            .grouped(&self.board, &gear, Model::Calibrated);
        c.true_members = groups[7];
        c.ionic_members = groups[0];
        let kda =
            lineup::Lineup::from(&self.board, &gear, Model::Calibrated, &groups, choices).stars;
        c.active = lineup::active_mask(&groups, kda);
        c.qualifying_traits = c.active.count_ones() as usize
            + usize::from(lineup::collaborators(&self.board, choices.guests) >= 3);
        c.choreographers = groups[22];
        let tour = c.tours.open(
            &self.board,
            &gear,
            &groups,
            kda,
            self.level,
            choices.feature,
        );
        let tags = c
            .account
            .cards()
            .iter()
            .filter_map(|&id| card(id).unwrap().combat)
            .collect::<Vec<_>>();
        let placement = crate::season::beach::placement(&self.board, &gear, c.instrument_cells);
        let mut history = AugmentHistory {
            shared_trait: c.shared_trait,
            four_cost_cell: c
                .board
                .iter()
                .position(|h| h.fourcing)
                .map(|i| self.board[i].2),
            running_wild,
            cooking_applied: true,
            statue_panel: c
                .plan
                .statue_panel
                .filter(|_| tags.contains(&Augment::ImmortalizedInTheater)),
            extra_spots: if groups[24] >= 2
                && tags.iter().any(|v| {
                    matches!(
                        v,
                        Augment::StakeholderManagement | Augment::StakeholderManagementPlus
                    )
                }) {
                c.spotlights[1..]
                    .iter()
                    .copied()
                    .filter(|&p| self.board.iter().any(|u| u.2 == p))
                    .collect()
            } else {
                vec![]
            },
            tour,
            heat: Some((self.progress.heat_x2 / 2).min(10000) as u16),
            fan_stars: Some(c.three_stars),
            dummies: c.dummy_lineup(&self.board, placement.cells),
            mix: c
                .plan
                .mix
                .map(|v| crate::study::mix::balance(groups[18], v)),
            solo_leveling: c.solo_left > 0 && self.board.len() == 1,
            roll_health: (c.windfalls.health != 0).then_some(c.windfalls.health),
            bling: Some(c.quests.earned as u16),
            pvp_rounds: Some(c.account.pvp_rounds as u8),
            interest: Some(c.account.total_interest as u16),
            lost_health: Some((100 - self.hp).max(0) as u16),
            gifts: Some(c.quests.totals.cheers as u16),
            executions: Some(c.quests.totals.executions),
            idol_takedowns: Some(c.quests.totals.idol_takedowns),
            lightning_kills: Some(c.quests.totals.lightning_kills),
            ..Default::default()
        };
        for (p, h) in self.board.iter().zip(&c.board) {
            history.units.push(HolderHistory {
                cell: p.2,
                cooking_grants: h.cooking_grants,
                ribbon_kills: h.ribbons,
                sword_takedowns: h.swords,
                spent_beats: (p.0 == 92).then_some(h.spent_beats),
                fame: (p.0 == 20).then_some(h.fame),
                quest_gold: (p.0 == 20).then_some(self.gold.max(0) as u16),
                fights: h.fights,
                cap_takedowns: h.caps,
                hats: h.items.contains(&80).then_some(h.hats),
                blade_takedowns: h.blades,
                heart_intervals: h.intervals,
                boosts: h.boosts,
                ..Default::default()
            });
        }
        let wallet = vec![self.gold.clamp(0, 255) as u8; self.board.len()];
        let cover = placement.cover;
        Side {
            gear,
            tags,
            history,
            cover,
            choices,
            wallet,
        }
    }
    // Real seats only. Neither an opponent's progress rows nor a second
    // combat fought by this seat's ghost may pay out to the owner.
    pub(super) fn artifact_rewards(&mut self, res: &ResultData, offset: usize) {
        let c = self.career.as_mut().unwrap();
        for row in &res.progress {
            let Some(h) = row
                .unit
                .checked_sub(offset)
                .and_then(|i| c.board.get_mut(i))
            else {
                continue;
            };
            if let Some(income) = row.artifact_gold {
                self.gold += income.total();
            }
            if let Some(hats) = row.hats {
                if h.items.contains(&80) {
                    h.hats = hats;
                }
            }
        }
    }
    pub(super) fn settle_career(
        &mut self,
        res: &ResultData,
        right: bool,
        split: usize,
        enemy_len: usize,
        behind: bool,
    ) {
        let offset = if right { split } else { 0 };
        let foe_offset = if right { 0 } else { split };
        let won = if right {
            res.signed < 0
        } else {
            res.signed > 0
        };
        let kills = res.summary[foe_offset..foe_offset + enemy_len]
            .iter()
            .filter(|s| s.0 == 0)
            .count() as i32;
        let c = self.career.as_mut().unwrap();
        self.progress.heat_x2 += 2 * res.counters[usize::from(right)].extra_heat;
        let remix = c.tours.complete[3] && c.true_members >= 5;
        let previous = c.quests.earned;
        let credit = res.counters[usize::from(right)].tour.unwrap_or_default();
        c.tours
            .settle((res.signed != 0).then_some(won), credit, self.level);
        let paid = c.quests.after_pvp_members(
            c.true_members,
            res.counters[usize::from(right)],
            kills,
            won,
        );
        if remix && !c.quests.b_side {
            let additional = c.quests.earned - previous;
            c.quests.earned += additional;
            c.quests.bling += additional;
        }
        if remix && c.quests.b_side {
            self.gold += credit.remix_kills;
        }
        let signed_kills = res.counters[usize::from(right)].contract_kills;
        if signed_kills > 0 {
            if let Some((idx, _)) = self
                .board
                .iter()
                .enumerate()
                .filter(|(_, v)| v.0 == 74)
                .max_by_key(|(idx, v)| (v.1, c.board[*idx].items.len(), std::cmp::Reverse(v.2)))
            {
                c.board[idx].boosts.health += (25 * signed_kills) as u16;
            }
        }
        let empty = c.bag.iter().all(|&v| matches!(v, 140..=160));
        let mut g = c.account.after_pvp(won, behind, empty);
        if c.selectors.beast && !c.selectors.ascended {
            if won {
                c.selectors.losses = 0;
                g.xp += if self.level == 10 { 200 } else { 4 };
            } else if res.signed != 0 {
                c.selectors.losses += 1;
            } else {
                c.selectors.losses = 0;
            }
        }
        c.selectors.meeps += res.counters[usize::from(right)].meeps;
        g.gold += res.counters[usize::from(right)].mix_gold;
        g.health += paid.health;
        g.xp += paid.xp;
        for _ in 0..paid.copies {
            c.draws.push(super::rewards::Draw::Member);
        }
        for row in &res.progress {
            if let Some(h) = row
                .unit
                .checked_sub(offset)
                .and_then(|i| c.board.get_mut(i))
            {
                if let Some(n) = row.ribbon_kills {
                    h.ribbons = n;
                }
                if let Some(n) = row.sword_takedowns {
                    h.swords = n;
                }
                if let Some(n) = row.spent_beats {
                    for _ in 0..quests::earned_emblems(h.spent_beats, n) {
                        if let Some(item) = items::inactive_emblem(c.active, &mut c.rewards) {
                            items::grant(&mut c.bag, item);
                        } else {
                            c.pending_rewards.push("inactive_emblem".into())
                        }
                    }
                    h.spent_beats = n;
                }
                if let Some(n) = row.intervals {
                    h.intervals += n;
                }
                if let Some(n) = row.fame {
                    h.fame = n;
                }
                g.gold += i32::from(row.gold_earned.unwrap_or(0));
            }
        }
        for (index, h) in c.board.iter_mut().enumerate() {
            if c.account.cards().contains(&21) {
                h.fights += 1;
            }
            let takedowns = res.contributions[offset + index].1 as u16;
            if c.account.cards().contains(&74) && h.items.contains(&35) {
                h.caps += takedowns
            }
            if c.account.cards().contains(&75) && h.items.contains(&30) {
                h.blades += takedowns
            }
            let u = &self.board[index];
            if c.quests.b_side && u.0 == 72 {
                let prev = h.b_assists;
                h.b_assists += res.contributions[offset + index].1 as u16;
                g.health += i32::from(h.b_assists / 4 - prev / 4) * if u.1 == 3 { 10 } else { 1 };
            }
            for &id in &h.items {
                let eligible = match id {
                    11 => won,
                    12 => res.ticks >= 40,
                    13 => res.summary[offset + index].0 == 0,
                    _ => false,
                };
                if eligible && c.items.below(10) == 0 {
                    g.gold += 1;
                }
            }
        }
        if c.quests.b_side && !won && c.account.cards().contains(&91) && c.true_members >= 3 {
            g.gold += 3;
        }
        self.apply_grant(g);
        self.quest_unlocks();
    }
    pub(super) fn quest_unlocks(&mut self) {
        let Some(c) = &self.career else { return };
        let rewards = c.quests.unlocks(self.level).collect::<Vec<_>>();
        for k in rewards {
            self.unlock(k);
        }
    }
    pub(super) fn season_actions(&self, ids: &mut Vec<usize>) {
        let Some(c) = self.career.as_ref() else {
            return;
        };
        if c.tracks.iter().any(|s| s.id == 215 && s.rounds < 3) {
            ids.retain(|&i| !matches!(i, 1 | 3..=8))
        } else if c.quests.can_buy(&self.board, self.gold) {
            ids.push(BUY_INSTRUMENT);
        }
        if self.active_remix() {
            ids.push(super::prizes::FLIP);
        }
        c.select_actions(&self.board, ids);
        c.instrument_actions(&self.board, ids);
        self.bench_actions(ids);
        if c.bag.contains(&148) {
            for (j, h) in c.board.iter().enumerate() {
                let mut candidates = h
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, k)| (14..=49).contains(*k));
                candidates.next();
                ids.extend(candidates.map(|(k, _)| 867 + 3 * j + k));
            }
        }
        let feature = c.feature(&self.board);
        for (n, &id) in c.bag.iter().enumerate() {
            for (j, (p, h)) in self.board.iter().zip(&c.board).enumerate() {
                if id == 76
                    && c.account.cards().contains(&117)
                    && !h.items.contains(&76)
                    && self.squad_used() >= self.squad_limit()
                {
                    continue;
                }
                if matches!(id, 143 | 144)
                    || h.accepts_with(p.0, id, feature)
                    || items::can_copy(id, p.0) && self.bench.len() < 9
                {
                    ids.push(USE_ITEM + WIDTH * n + j);
                }
            }
        }
    }
    pub(super) fn season_action(&mut self, id: usize, stock: &mut [i32; 94]) {
        let c = self.career.as_mut().unwrap();
        match id {
            super::special_shop::BUY..=super::special_shop::SKIP => self.settle_fours(id, stock),
            super::prizes::CASH_OUT | super::prizes::KEEP => {
                self.resolve_bling(id == super::prizes::CASH_OUT)
            }
            super::choices::FEATURE..=532 => {
                c.selectors.band = Some(super::choices::BANDS[id - super::choices::FEATURE]);
                self.items();
            }
            super::prizes::FLIP => {
                c.quests.b_side = !c.quests.b_side;
            }
            super::choices::FIRST..=865 => {
                let rank = usize::from(id >= super::choices::SECOND);
                let p = (id - super::choices::FIRST) % WIDTH;
                c.selectors.bias[rank] = Some(self.board[p].0);
            }
            867..=950 => {
                let index = c.bag.iter().position(|&v| v == 148).unwrap();
                let k = c.board[(id - 867) / 3].upgrade((id - 867) % 3).unwrap();
                c.bag.remove(index);
                items::grant(&mut c.bag, k);
            }
            super::choices::SELL_MEEP => {
                c.selectors.meeps -= 1;
                self.xp(1);
            }
            600..=617 => {
                let j = id - 600 + 10;
                let p = self.board.remove(j);
                let h = c.board.remove(j);
                c.sell_items(h.items);
                if h.boosts.contract {
                    c.bag.push(149);
                }
                stock[p.0] += super::player::copies(&p);
                self.gold += super::bench::sale_value(&p);
            }
            620..=637 => {
                let j = id - 620 + 10;
                let mut p = self.board.remove(j);
                p.2 = -1;
                self.bench.push(p);
                let mut h = c.board.remove(j);
                h.withdraw(&mut c.bag);
                c.bench.push(h);
            }
            640..=801 => {
                let b = (id - 640) / 18;
                let i = (id - 640) % 18 + 10;
                let a = &mut self.bench[b];
                let v = &mut self.board[i];
                std::mem::swap(a, v);
                std::mem::swap(&mut a.2, &mut v.2);
                let h = &mut c.board[i];
                h.withdraw(&mut c.bag);
                std::mem::swap(h, &mut c.bench[b]);
                self.items();
            }
            super::bench::MOVE_SLOT..=21080 => self.move_bench_slot(id),
            super::instruments::PIN..=super::instruments::CLEAR => c.instrument_action(id),
            EXTRA_MOVE.. => {
                let i = (id - EXTRA_MOVE) / 28 + 10;
                let cell = ((id - EXTRA_MOVE) % 28) as i32;
                let prior = self.board[i].2;
                if let Some(p) = self.board.iter_mut().find(|p| p.2 == cell) {
                    p.2 = prior;
                }
                self.board[i].2 = cell;
            }
            PICK_ITEM..=524 => {
                self.gold += c.pick_armory(id - PICK_ITEM);
            }
            BUY_INSTRUMENT => {
                c.quests.buy(&self.board, &mut self.gold).unwrap();
                self.quest_unlocks();
            }
            CHANGE_CARD..=516 => {
                let k = id - CHANGE_CARD;
                c.offers.replace(k).unwrap();
                self.upgrades[k] = card(c.offers.visible[k]).unwrap().key.clone();
            }
            USE_ITEM.. => {
                let n = (id - USE_ITEM) / WIDTH;
                let j = (id - USE_ITEM) % WIDTH;
                let key = self.board[j].0;
                let x = c.bag[n];
                if matches!(x, 143 | 144) {
                    c.bag.remove(n);
                    c.offer_armory(crate::season::armory::Kind::Tailored(key, x == 144));
                } else if items::can_copy(x, key) {
                    if stock[key] > 0 {
                        c.bag.remove(n);
                        stock[key] -= 1;
                        self.receive(key);
                    } else {
                        // No card is created and the consumable stays available.
                    }
                } else {
                    let feature = c.feature(&self.board);
                    let crafted = c.board[j]
                        .apply_with(key, &mut c.bag, n, &mut c.items, feature)
                        .unwrap();
                    if x == 168 && !c.selectors.beast {
                        c.selectors.beast = true;
                        self.xp(self.hp.max(0) / 5);
                    } else if crafted && c.account.has(Hook::Crafted) {
                        c.account.free_rolls += 2;
                    }
                }
                self.items();
            }
            _ => unreachable!(),
        }
    }
}
