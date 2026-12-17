use super::seat::{move_start, swap_action, Seat, BUY_INSTRUMENT, CHANGE_CARD};
use super::*;
use crate::combat::ResultData;
use crate::rules::{counts, Role, RECIPES};
use crate::season::{economy::Hook, items::Holder};

const XP: [i32; 10] = [0, 2, 2, 6, 10, 20, 36, 60, 68, 68];
pub const MOVE: usize = 137;
pub const EQUIP: usize = MOVE + 280;
pub const DRAFT: usize = EQUIP + 80;
pub const UPGRADE: usize = DRAFT + 8;
pub const LIMIT: usize = 32;

#[derive(Default, Serialize)]
pub(super) struct Progress {
    casts: i32,
    kills: i32,
    pub(super) heat_x2: i32,
    damage_with_65: i32,
}

pub(super) struct Player {
    pub(super) career: Option<Box<Seat>>,
    pub hp: i32,
    pub gold: i32,
    pub xp: i32,
    pub level: usize,
    pub streak: i32,
    pub high: i32,
    pub board: Vec<Piece>,
    pub bench: Vec<Piece>,
    pub shop: [Option<usize>; 5],
    pub bag: Vec<usize>,
    pub locked: bool,
    pub remaining: usize,
    pub unlocked: [bool; 94],
    pub pending: Vec<usize>,
    pub ignored: [i32; 94],
    pub rolls: usize,
    pub interest: i32,
    pub damage: i32,
    pub progress: Progress,
    pub perks: Vec<String>,
    pub upgrades: Vec<String>,
    pub choice: Random,
    pub draws: Random,
    pub policy: Random,
}
pub fn copies(p: &Piece) -> i32 {
    [1, 3, 9, 27][p.1 - 1]
}
fn attach(items: &mut Vec<usize>, item: usize) -> bool {
    if item < 4 {
        if let Some(a) = items.iter_mut().find(|k| **k < 4) {
            let recipe = [item.min(*a), item.max(*a)];
            *a = RECIPES.iter().position(|r| *r == recipe).unwrap();
            return true;
        }
    }
    if items.len() == 3 {
        return false;
    }
    items.push(item);
    true
}
impl Player {
    pub fn new(seed: i64, i: usize) -> Self {
        let stream = |k: &str| Random::named(&format!("{seed}/{k}/{i}"));
        Self {
            career: None,
            hp: 100,
            gold: 0,
            xp: 0,
            level: 1,
            streak: 0,
            high: 0,
            board: vec![],
            bench: vec![],
            shop: [None; 5],
            bag: vec![],
            locked: false,
            remaining: LIMIT,
            unlocked: [false; 94],
            pending: vec![],
            ignored: [0; 94],
            rolls: 0,
            interest: 0,
            damage: 0,
            progress: Progress::default(),
            perks: vec![],
            upgrades: vec![],
            choice: stream("choice"),
            draws: stream("shop"),
            policy: stream("policy"),
        }
    }
    pub fn xp(&mut self, n: i32) {
        self.xp += n;
        let discount = if self.career.as_ref().is_some_and(|c| c.encounter == Some(3)) {
            2
        } else {
            0
        };
        while self.level < 10 && self.xp >= (XP[self.level] - discount).max(2) {
            self.xp -= (XP[self.level] - discount).max(2);
            self.level += 1;
            if let Some(c) = &self.career {
                let g = c.account.level_reward(self.level);
                self.apply_grant(g);
                self.gift_level();
                self.quest_unlocks();
            }
        }
        if self.level == 10 && self.career.as_ref().is_some_and(|c| c.selectors.beast) {
            if self.xp >= 999 {
                self.level = 11;
                self.xp = 0;
                self.career.as_mut().unwrap().selectors.ascended = true;
                self.gift_level();
                self.quest_unlocks();
            }
        } else if self.level >= 10 {
            self.xp = 0
        }
    }
    pub fn unlock(&mut self, k: usize) {
        if !self.unlocked[k] && !(matches!(k, 71 | 72) && (self.unlocked[71] || self.unlocked[72]))
        {
            self.unlocked[k] = true;
            self.pending.push(k)
        }
    }
    pub fn pairs(&self, k: usize) -> usize {
        self.board
            .iter()
            .chain(&self.bench)
            .filter(|u| u.0 == k && u.1 == 1)
            .count()
    }
    pub fn legal(&self) -> Vec<usize> {
        if !self.upgrades.is_empty() {
            let mut ids = (UPGRADE..UPGRADE + self.upgrades.len()).collect::<Vec<_>>();
            if let Some(c) = &self.career {
                ids.extend(
                    (0..3)
                        .filter(|&k| c.offers.replaceable(k))
                        .map(|k| CHANGE_CARD + k),
                );
            }
            return ids;
        }
        if let Some(c) = &self.career {
            if !c.four_shop.is_empty() {
                return self.four_actions();
            }
            if c.prizes.exchange {
                return vec![super::prizes::CASH_OUT, super::prizes::KEEP];
            }
            if !c.armory.choices.is_empty() {
                return (super::seat::PICK_ITEM..super::seat::PICK_ITEM + c.armory.choices.len())
                    .collect();
            }
        }
        let mut ids = vec![0];
        let b = self.board.len();
        let n = self.bench.len();
        if self.level > 1 {
            ids.push(3);
            if self.gold >= 2
                || self
                    .career
                    .as_ref()
                    .is_some_and(|c| c.account.free_rolls > 0)
            {
                ids.push(1)
            }
            if self.gold
                >= self
                    .career
                    .as_ref()
                    .map_or(4, |c| c.account.xp_purchase().0)
                && self.level < 10
            {
                ids.push(2)
            }
            for (slot, &key) in self.shop.iter().enumerate() {
                if key.is_some_and(|k| {
                    RULES.units[k].cost <= self.gold && (n < 9 || self.pairs(k) >= 2)
                }) {
                    ids.push(4 + slot)
                }
            }
            let locked = |i: usize| {
                self.career
                    .as_ref()
                    .is_some_and(|c| c.board[i].fights > 0 && c.account.cards().contains(&21))
            };
            for i in 0..b {
                if locked(i) {
                    continue;
                }
                ids.push(if i < 10 { 9 + i } else { 600 + i - 10 });
                if n < 9 {
                    ids.push(if i < 10 { 37 + i } else { 620 + i - 10 })
                }
            }
            let slots = self.squad_limit();
            let used = self.squad_used();
            for i in 0..n {
                let need = used + self.slot_cost(false, i);
                ids.push(19 + i);
                if need <= slots {
                    ids.push(28 + i)
                }
                ids.extend(
                    (0..b)
                        .filter(|&j| !locked(j) && need <= slots + self.slot_cost(true, j))
                        .map(|j| swap_action(i, j)),
                )
            }
        }
        for (i, p) in self.board.iter().enumerate() {
            let start = move_start(i);
            let current = start + p.2 as usize;
            ids.extend(start..current);
            ids.extend(current + 1..start + 28);
            for (j, &item) in self.bag.iter().enumerate() {
                if p.3.len() < 3 || item < 4 && p.3.iter().any(|&id| id < 4) {
                    ids.push(EQUIP + 10 * j + i)
                }
            }
        }
        self.season_actions(&mut ids);
        ids
    }
    fn buy(&mut self, slot: usize) {
        let k = self.shop[slot].take().unwrap();
        let cost = RULES.units[k].cost;
        self.gold -= cost;
        self.ignored[k] = 0;
        if let Some(c) = &mut self.career {
            c.account.bought = true;
            c.purchased(k);
        }
        self.receive(k);
    }
    pub(super) fn receive(&mut self, k: usize) {
        self.receive_ranked(k, 1)
    }
    pub(super) fn receive_ranked(&mut self, k: usize, stars: usize) {
        self.receive_equipped(k, stars, Holder::default());
    }
    pub(super) fn receive_equipped(&mut self, k: usize, stars: usize, holder: Holder) {
        if let Some(c) = &mut self.career {
            c.bench.push(holder);
            if stars > 1 {
                c.promoted(k, stars);
            }
        }
        self.bench.push(Piece(k, stars, -1, vec![]));
        self.merge_copies(k, stars);
    }
    pub(super) fn merge_copies(&mut self, k: usize, stars: usize) {
        let cost = RULES.units[k].cost;
        for z in stars..=if cost == 1 { 3 } else { 2 } {
            if z == 2
                && self
                    .career
                    .as_ref()
                    .is_some_and(|c| c.account.cards().contains(&44))
            {
                break;
            }
            let mut group: Vec<_> = self
                .board
                .iter()
                .chain(&self.bench)
                .filter(|u| u.0 == k && u.1 == z)
                .take(3)
                .cloned()
                .collect();
            if group.len() < 3 {
                break;
            }
            let cell = group[0].2;
            let mut combined = Holder::default();
            for p in &group {
                let v = if p.2 < 0 {
                    &mut self.bench
                } else {
                    &mut self.board
                };
                let index = v.iter().position(|q| q == p).unwrap();
                v.remove(index);
                if let Some(c) = &mut self.career {
                    let h = if p.2 < 0 {
                        c.bench.remove(index)
                    } else {
                        c.board.remove(index)
                    };
                    combined.merge(k, h, &mut c.bag);
                }
            }
            let mut items: Vec<_> = group.drain(..).flat_map(|u| u.3).collect();
            items.sort_by_key(|&x| x < 4);
            let mut piece = Piece(k, z + 1, cell, vec![]);
            for item in items {
                if !attach(&mut piece.3, item) {
                    self.bag.push(item)
                }
            }
            if let Some(c) = &mut self.career {
                c.promoted(k, z + 1);
                if cell < 0 {
                    c.bench.push(combined);
                } else {
                    c.board.push(combined);
                }
            }
            if cell < 0 {
                self.bench.push(piece)
            } else {
                self.board.push(piece)
            }
        }
        if matches!(k, 51 | 67)
            && self
                .board
                .iter()
                .chain(&self.bench)
                .any(|u| u.0 == k && u.1 >= 2)
        {
            self.unlock(73)
        }
    }
    pub fn act(&mut self, id: usize, stock: &mut [i32; 94]) {
        if id >= BUY_INSTRUMENT {
            return self.season_action(id, stock);
        }
        if let Some(c) = &mut self.career {
            c.on_move(id);
        }
        match id {
            0 => self.remaining = 0,
            1 => {
                if let Some(c) = &mut self.career {
                    if c.account.free_rolls > 0 {
                        c.account.free_rolls -= 1;
                    } else {
                        self.gold -= 2;
                    }
                    if c.account.has(Hook::Ticket) && c.cards.below(100) < 45 {
                        c.account.free_rolls += 1;
                    }
                } else {
                    self.gold -= 2;
                }
            }
            2 => {
                let (price, n) = self
                    .career
                    .as_ref()
                    .map_or((4, 4), |c| c.account.xp_purchase());
                self.gold -= price;
                self.xp(n)
            }
            3 => self.locked = !self.locked,
            4..=8 => self.buy(id - 4),
            9..=27 => {
                let p = if id < 19 {
                    self.board.remove(id - 9)
                } else {
                    self.bench.remove(id - 19)
                };
                stock[p.0] += copies(&p);
                self.gold += super::bench::sale_value(&p);
                self.bag.extend(p.3)
            }
            28..=36 => {
                let mut p = self.bench.remove(id - 28);
                p.2 = (0..28)
                    .find(|&c| !self.board.iter().any(|q| q.2 == c))
                    .unwrap();
                self.board.push(p)
            }
            37..=46 => {
                let mut p = self.board.remove(id - 37);
                p.2 = -1;
                self.bench.push(p)
            }
            47..=136 => {
                let a = &mut self.bench[(id - 47) / 10];
                let b = &mut self.board[(id - 47) % 10];
                std::mem::swap(a, b);
                std::mem::swap(&mut a.2, &mut b.2)
            }
            MOVE..=416 => {
                let i = (id - MOVE) / 28;
                let cell = ((id - MOVE) % 28) as i32;
                let old = self.board[i].2;
                if let Some(p) = self.board.iter_mut().find(|p| p.2 == cell) {
                    p.2 = old
                }
                self.board[i].2 = cell
            }
            EQUIP..=496 => {
                let item = self.bag.remove((id - EQUIP) / 10);
                assert!(attach(&mut self.board[(id - EQUIP) % 10].3, item))
            }
            UPGRADE..=507 => {
                if self
                    .career
                    .as_ref()
                    .is_some_and(|c| !c.offers.visible.is_empty())
                {
                    let c = self.career.as_mut().unwrap();
                    let k = c.offers.visible[id - UPGRADE];
                    let grant = c
                        .account
                        .pick(
                            k,
                            c.stage,
                            self.gold,
                            self.progress.heat_x2 / 2,
                            &mut c.cards,
                        )
                        .unwrap();
                    c.offers = Default::default();
                    self.upgrades.clear();
                    self.apply_pick(k, grant, stock);
                    self.bonus_pick(k, stock);
                    self.items();
                    return;
                }
                let choice = self.upgrades.remove(id - UPGRADE);
                self.upgrades.clear();
                match choice.as_str() {
                    "grant" => self.gold += 8,
                    "study" => self.xp(8),
                    _ => (),
                }
                self.perks.push(choice)
            }
            _ => unreachable!(),
        }
        if matches!(id,2|4..=8|28..=36|47..=136|417..=496|505..=507) {
            self.items()
        }
    }
    pub(super) fn items(&mut self) {
        if self
            .career
            .as_ref()
            .is_some_and(|c| c.account.cards().contains(&117))
        {
            self.free_excess_mail();
        }
        let named = self.named_items();
        let feature = self
            .career
            .as_ref()
            .map(|c| c.feature(&self.board))
            .unwrap_or_default();
        for i in 0..self.board.len() {
            let Piece(k, z, _, ref items) = self.board[i];
            let n = self
                .career
                .as_ref()
                .map_or(items.len(), |c| c.board[i].items.len());
            if n == 0 {
                continue;
            }
            let guard = named.as_ref().map_or_else(
                || items.contains(&1),
                |items| items[i].contains(&crate::combat::Gear::Vest),
            );
            let s = &RULES.units[k];
            let groups = named.as_ref().map_or(s.groups, |g| {
                crate::study::lineup::membership(k, &g[i], crate::combat::Model::Calibrated)
                    | feature.bits(k)
            });
            let has = |bit: usize| groups & (1 << bit) != 0;
            if k == 13 && z >= 2 {
                self.unlock(5)
            }
            if k == 15 && z >= 2 {
                self.unlock(47)
            }
            if n >= 2 {
                if has(15) {
                    self.unlock(16)
                }
                if has(4) || has(23) || has(3) {
                    self.unlock(30)
                }
            }
            if self.level >= 7 {
                if guard && matches!(s.role, Role::Caster | Role::Marksman) {
                    self.unlock(50)
                }
                if n == 3 && (has(0) || has(21)) {
                    self.unlock(56)
                }
            }
        }
    }
    pub fn deployment(&mut self) {
        self.items();
        let named = self.named_items();
        let feature = self
            .career
            .as_ref()
            .map(|c| c.feature(&self.board))
            .unwrap_or_default();
        let gear = named.as_deref().unwrap_or_default();
        if let Some(c) = &self.career {
            let cover =
                crate::season::beach::placement(&self.board, gear, c.instrument_cells).cover;
            if crate::season::quests::all_tiers(&self.board, cover) {
                self.unlock(84);
            }
            self.quest_unlocks();
        }
        // Compute the best eligible copy separately for each union. An
        // emblem on a 1-star unit cannot borrow an unequipped copy's stars.
        let mut membership = [0u32; 28];
        for (i, p) in self.board.iter().enumerate() {
            membership[i] = feature.bits(p.0)
                | crate::study::lineup::membership(
                    p.0,
                    gear.get(i).map_or(&[][..], Vec::as_slice),
                    crate::combat::Model::Calibrated,
                );
        }
        let score = |board: &[Piece], a: usize, b: usize, weighted: bool| {
            let mask = (1 << a) | (1 << b);
            let mut stars = [0; 94];
            let mut total = 0;
            for (p, bits) in board.iter().zip(&membership) {
                if bits & mask != 0 {
                    let next = if weighted { p.1 } else { 1 };
                    if next > stars[p.0] {
                        total += next - stars[p.0];
                        stars[p.0] = next;
                    }
                }
            }
            total
        };
        for (key, level, total, weighted, a, b) in [
            (39, 3, 3, false, 10, 23),
            (51, 7, 4, false, 6, 12),
            (57, 7, 4, false, 2, 16),
            (63, 7, 5, true, 13, 3),
            (66, 7, 6, true, 7, 5),
            (70, 7, 5, false, 15, 14),
            (71, 3, 12, true, 10, 10),
            (79, 3, 9, true, 2, 2),
        ] {
            // These three rows specify only a team / star count. Extra
            // deployment slots can meet it before a player reaches level 3.
            let eligible =
                self.level >= level || self.career.is_some() && matches!(key, 39 | 71 | 79);
            if eligible && score(&self.board, a, b, weighted) >= total {
                self.unlock(key)
            }
        }
        if self.level >= 8 && self.board.iter().filter(|p| p.2 < 14).count() == 1 {
            self.unlock(88)
        }
        if self.level >= 9 {
            let c = feature.grouped(&self.board, gear, crate::combat::Model::Calibrated);
            let guests = self
                .career
                .as_ref()
                .and_then(|s| crate::season::quests::guest_mask(s.collab))
                .unwrap_or_default();
            if crate::study::lineup::active_total(
                &c,
                score(&self.board, 10, 10, true),
                &self.board,
                guests,
            ) >= 9
            {
                self.unlock(92)
            }
        }
    }
    pub fn income(&mut self, round: (usize, usize)) {
        let mut income = None;
        if let Some(c) = &mut self.career {
            c.last_income =
                c.account
                    .enter(round, self.gold, self.streak, self.progress.heat_x2 / 2);
            income = Some(c.last_income);
        }
        let interest = income.map_or_else(|| 5.min(self.gold / 10), |v| v.interest);
        if self.board.iter().any(|u| u.0 == 65) {
            self.interest += interest;
            if self.interest >= 25 {
                self.unlock(76)
            }
        }
        if let Some(v) = income {
            self.apply_grant(v.payment());
            return;
        }
        let bonus = [3, 5, 6]
            .into_iter()
            .filter(|&x| self.streak.abs() >= x)
            .count() as i32;
        self.gold += 5
            + interest
            + bonus
            + i32::from(self.gold >= 20 && self.perks.iter().any(|s| s == "savings"));
        self.xp(2)
    }
    pub(super) fn combat_end_gold(&mut self) {
        if self.level >= 7 && self.gold >= 85 {
            self.unlock(82);
        }
    }
    pub fn pvp(&mut self, result: &ResultData, right: bool, split: usize) {
        let signed = if right { -result.signed } else { result.signed };
        let advance = |x: i32| {
            if signed > 0 {
                x.max(0) + 1
            } else {
                x.min(0) - 1
            }
        };
        self.hp += signed.min(0) - result.draw_loss;
        if let Some(c) = &self.career {
            self.streak = c.account.next_streak(self.streak, signed > 0);
        } else {
            self.gold += i32::from(signed > 0);
            self.streak = advance(self.streak);
        }
        if self.level >= 8 {
            // Four wins or three losses refer to combats. A payout
            // multiplier like Quick Streaks changes only the economy counter.
            self.high = advance(self.high);
            if self.high >= 4 || self.high <= -3 {
                self.unlock(91)
            }
        }
        if self.career.is_none() {
            self.combat_end_gold();
        }
        let ordinary = result.summary.len() - result.summons.len();
        let (a, b) = result.summary[..ordinary].split_at(split);
        let (own, foes, offset) = if right { (b, a, split) } else { (a, b, 0) };
        if self.board.iter().any(|u| u.0 == 65) {
            self.damage += signed.max(0);
            if self.damage >= 40 {
                self.unlock(77)
            }
            self.progress.damage_with_65 += own.iter().map(|s| s.1).sum::<i32>();
        }
        let named = self.named_items();
        let n = named
            .as_ref()
            .map_or_else(
                || counts(&self.board)[9],
                |g| {
                    crate::study::lineup::grouped(&self.board, g, crate::combat::Model::Calibrated)
                        [9]
                },
            )
            .min(5);
        if n >= 2 {
            self.progress.kills += foes.iter().filter(|s| s.0 == 0).count() as i32;
            let mut featured = [0usize; 94];
            let mut assists = 0;
            for (idx, p) in self.board.iter().enumerate() {
                if RULES.units[p.0].has(9)
                    || self.career.as_ref().is_some_and(|c| c.board[idx].group(9))
                {
                    let (casts, takedowns) = result.contributions[offset + idx];
                    self.progress.casts += casts;
                    if self.career.is_some() {
                        featured[p.0] = featured[p.0].max(p.1);
                        assists += takedowns as i32;
                    } else {
                        self.progress.heat_x2 +=
                            ([3, 6, 12, 40][p.1 - 1] + takedowns as i32) * [2, 3, 5, 6][n - 2];
                    }
                }
            }
            if self.career.is_some() {
                let base: i32 = featured.iter().map(|&s| [0, 3, 6, 12, 40][s]).sum();
                self.progress.heat_x2 += (base + assists) * [2, 3, 5, 6][n - 2];
            }
        }
        if self.progress.casts >= 10 {
            self.unlock(24)
        }
        if self.progress.kills >= 5 {
            self.unlock(32)
        }
        if self.progress.damage_with_65 >= 25000 {
            self.unlock(64)
        }
        if self.progress.heat_x2 >= 1800 {
            self.unlock(85)
        }
    }
}
