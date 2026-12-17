//! Capacity is an inventory effect. Gold is settled once per real seat
//! through a dedicated stream, independently of shops and combat tiebreaks.
use super::seat::Seat;
use crate::{combat::ResultData, season::items::Holder};

impl Seat {
    pub(super) fn tactician_slots(&self) -> usize {
        self.bag.iter().filter(|id| matches!(id, 11..=13)).count()
            + self
                .board
                .iter()
                .chain(&self.bench)
                .chain(self.overflow.iter().map(|(_, h)| h))
                .map(Holder::has_crown)
                .sum::<usize>()
    }
    fn eligible_tacticians(&self, won: bool, ticks: i32, summary: &[(i32, i32)]) -> [u16; 3] {
        let mut eligible = [0; 3];
        // Like the extra slot, non-holder-specific effects are assumed to
        // work from inventory. Only a deployed fallen unit can pay a Shield.
        for &item in self
            .bag
            .iter()
            .chain(self.bench.iter().flat_map(|h| &h.items))
            .chain(self.overflow.iter().flat_map(|(_, h)| &h.items))
        {
            match item {
                11 if won => eligible[0] += 1,
                12 if ticks >= 40 => eligible[1] += 1,
                _ => (),
            }
        }
        for (i, h) in self.board.iter().enumerate() {
            for item in &h.items {
                match item {
                    11 if won => eligible[0] += 1,
                    12 if ticks >= 40 => eligible[1] += 1,
                    13 if summary[i].0 == 0 => eligible[2] += 1,
                    _ => (),
                }
            }
        }
        eligible
    }

    pub(super) fn tactician_rewards(
        &mut self,
        res: &ResultData,
        side: usize,
        offset: usize,
    ) -> i32 {
        let won = if side == 0 {
            res.signed > 0
        } else {
            res.signed < 0
        };
        let rolls = self.eligible_tacticians(won, res.ticks, &res.summary[offset..]);
        self.tactician_gold = rolls.map(|count| {
            (0..count)
                .filter(|_| self.tactician_rng.below(10) == 0)
                .count() as u16
        });
        self.tactician_gold.into_iter().map(i32::from).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Config, Game};
    use super::*;
    use crate::{rules::Piece, season::lobby::Plan};
    #[test]
    fn changing_holder_does_not_create_or_remove_a_deployment_slot() {
        let mut g = Game::season(18, Config::default()).unwrap();
        let p = &mut g.players[0];
        p.level = 3;
        let c = p.career.as_mut().unwrap();
        c.bag = vec![11, 12, 13, 9, 10];
        assert_eq!(p.squad_limit(), 6);
        p.season_action(1000, &mut g.stock);
        assert_eq!(p.squad_limit(), 6);
        p.act(37, &mut g.stock);
        assert_eq!(p.squad_limit(), 6);
        p.act(19, &mut g.stock);
        assert_eq!(p.squad_limit(), 6);
        let c = p.career.as_mut().unwrap();
        c.overflow.push((
            Piece(0, 1, -1, vec![]),
            Holder {
                items: vec![12],
                ..Default::default()
            },
        ));
        assert_eq!(p.squad_limit(), 7);
    }
    #[test]
    fn gold_rolls_respect_duration_outcome_and_only_the_wearers_own_death() {
        let mut c = Seat::new(19, 0, Plan::default(), 0, None);
        c.bag = vec![11, 12, 13];
        c.board = vec![
            Holder {
                items: vec![13],
                ..Default::default()
            },
            Holder::default(),
        ];
        assert_eq!(
            c.eligible_tacticians(false, 39, &[(1, 0), (0, 0)]),
            [0, 0, 0]
        );
        assert_eq!(
            c.eligible_tacticians(true, 39, &[(1, 0), (0, 0)]),
            [1, 0, 0]
        );
        assert_eq!(
            c.eligible_tacticians(false, 40, &[(0, 0), (1, 0)]),
            [0, 1, 1]
        );
        assert_eq!(
            c.eligible_tacticians(true, 80, &[(0, 0), (0, 0)]),
            [1, 1, 1]
        );
        let mut battle = ResultData {
            signed: -3,
            ticks: 40,
            summary: vec![(1, 0), (0, 0), (1, 0)],
            contributions: vec![],
            frames: vec![],
            counters: Default::default(),
            progress: vec![],
            summons: vec![],
            draw_loss: 0,
        };
        let mut total = [0u32; 3];
        for _ in 0..100_000 {
            let n = c.tactician_rewards(&battle, 1, 1);
            assert_eq!(n, c.tactician_gold.iter().copied().sum::<u16>() as i32);
            for (v, gold) in total.iter_mut().zip(c.tactician_gold) {
                *v += u32::from(gold);
            }
        }
        assert!(
            total.into_iter().all(|n| (9500..=10500).contains(&n)),
            "{total:?}"
        );
        battle.signed = 0;
        battle.ticks = 39;
        assert_eq!(c.tactician_rewards(&battle, 0, 0), 0);
        assert_eq!(c.tactician_gold, [0, 0, 0]);
    }
}
