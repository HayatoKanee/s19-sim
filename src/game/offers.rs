//! Extract a read-only snapshot at the start of a selection. Only the
//! generated pool uses it. A recorded choice is itself evidence of an offer.
use super::{player::copies, *};
use crate::{
    combat::Model,
    rules::Role,
    season::{catalog::card, quests::guest_mask, requirements::Position},
    study::{
        heroes::{sheet, Heroes},
        lineup::collaborators,
    },
};

impl Player {
    /// All offers, including paid mystery rewards, pass through the same
    /// card-specific effects. A bonus does not consume a later lobby choice.
    pub(super) fn apply_pick(
        &mut self,
        id: u16,
        payment: crate::season::economy::Grant,
        stock: &mut [i32; 94],
    ) {
        match id {
            14 | 178 => self.transform_board(id == 178, stock),
            108 => self.convert_team(stock),
            121 => self.streak = 4,
            230 => self.offer_fours(stock),
            _ => (),
        }
        self.gift_pick(id);
        self.apply_grant(payment);
    }

    pub(super) fn bonus_pick(&mut self, source: u16, stock: &mut [i32; 94]) {
        let Some(tier) = card(source).unwrap().grants_tier() else {
            return;
        };
        let state = self.offer_position();
        let c = self.career.as_mut().unwrap();
        let fixed = if c.plan.picks[c.stage - 2] == Some(source) {
            c.plan.extra()
        } else {
            None
        };
        let extra = fixed.or_else(|| {
            let pool = crate::season::catalog::CARDS
                .iter()
                .filter(|a| {
                    a.tier == tier
                        && a.grants_tier().is_none()
                        && a.can_offer(c.stage, c.account.cards(), c.encounter, Some(&state))
                })
                .map(|a| a.id)
                .collect::<Vec<_>>();
            (!pool.is_empty()).then(|| pool[c.cards.below(pool.len())])
        });
        let Some(id) = extra else {
            c.pending_rewards
                .push(format!("no_bonus_candidate:{source}"));
            return;
        };
        let Ok(pay) = c
            .account
            .pick_bonus(id, self.gold, self.progress.heat_x2 / 2, &mut c.cards)
        else {
            c.pending_rewards.push(format!("ineligible_bonus:{id}"));
            return;
        };
        self.apply_pick(id, pay, stock);
    }
    pub(super) fn offer_position(&self) -> Position {
        let c = self.career.as_ref().unwrap();
        let gear = self.named_items().unwrap();
        let feature = c.feature(&self.board);
        let tags = c
            .account
            .cards()
            .iter()
            .filter_map(|&k| card(k).ok()?.combat)
            .collect::<Vec<_>>();
        let heroes = Heroes::new(&self.board, &gear, &tags, Model::Calibrated);
        let mut groups = heroes.counts(&self.board, &gear, Model::Calibrated);
        feature.include(&mut groups, &self.board, &gear, Model::Calibrated);
        let mut stars = [0usize; 94];
        let mut deployed = 0u128;
        let mut gated = 0u128;
        let mut melee_gear = 0;
        let mut bare = 0;
        for (i, p) in self.board.iter().enumerate() {
            let k = p.0;
            let flags = heroes.groups(i, k, &gear[i], Model::Calibrated) | feature.bits(k);
            if flags & (1 << 10) != 0 {
                stars[k] = stars[k].max(p.1);
            }
            let count = c.board[i].items.len();
            let role = if heroes.active(i) {
                sheet(k).role
            } else {
                RULES.units[k].role
            };
            if matches!(role, Role::Fighter | Role::Assassin) {
                melee_gear = melee_gear.max(count);
            }
            bare += usize::from(count == 0);
            deployed |= 1u128 << k;
            if RULES.units[k].gated {
                gated |= 1u128 << k;
            }
        }
        let mut owned = [0i32; 94];
        for p in self.board.iter().chain(&self.bench) {
            owned[p.0] += copies(p);
        }
        let guests = collaborators(&self.board, guest_mask(c.collab).unwrap()) as usize;
        let managers = (1_u128 << 51) | (1_u128 << 74);
        Position {
            health: self.hp,
            gold: self.gold,
            groups,
            kda_stars: stars.into_iter().sum(),
            bare,
            melee_gear,
            gated: gated.count_ones() as usize,
            shared: groups.into_iter().max().unwrap().max(guests),
            managers: deployed & managers == managers,
            same: owned.into_iter().max().unwrap(),
            next_tier: c.next_tier,
            sampling_tables: c.sampling_tables,
        }
    }
}
