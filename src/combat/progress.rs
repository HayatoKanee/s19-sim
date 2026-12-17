//! Combat events that depend on a particular holder across casts.
use super::*;

impl Fight {
    pub(super) fn seed_progress(
        &mut self,
        gear: [&[Vec<Gear>]; 2],
        history: [Option<&AugmentHistory>; 2],
        choices: [OpeningChoices; 2],
    ) {
        for side in 0..2 {
            let offset = if side == 0 { 0 } else { self.split };
            let cell = |i: usize| {
                if side == 0 {
                    self.units[i].cell - 28
                } else {
                    27 - self.units[i].cell
                }
            };
            let strongest = |key: usize| {
                self.sides[side]
                    .iter()
                    .copied()
                    .filter(|&i| self.units[i].key == key)
                    .max_by_key(|&i| {
                        let v = &self.units[i];
                        (
                            v.four_star,
                            v.tier,
                            gear[side].get(i - offset).map_or(0, Vec::len),
                            std::cmp::Reverse(cell(i)),
                        )
                    })
            };
            self.teams[side].special = unique::Specials {
                fan_stars: history[side].and_then(|s| s.fan_stars),
                cow: strongest(50),
                mist: strongest(75),
                wind: strongest(76),
                disco: strongest(81),
                dance: strongest(86),
                vampire: strongest(88),
                bats: strongest(89),
                copies: strongest(91),
                score: strongest(78).is_some(),
                heat: strongest(85).is_some(),
                ..Default::default()
            };
            let annie = strongest(15);
            let kobuko = strongest(5);
            let guests = choices[side].guests;
            let present = self.sides[side]
                .iter()
                .fold(0u128, |m, &i| m | (1 << self.units[i].key));
            let bonus = match (present & guests).count_ones() {
                5.. => 22,
                3.. => 12,
                _ => 0,
            };
            self.teams[side].composer = self.sides[side]
                .iter()
                .copied()
                .filter(|&i| self.units[i].key == 43)
                .max_by_key(|&i| {
                    let v = &self.units[i];
                    let items = gear[side].get(i - offset).map_or(&[][..], Vec::as_slice);
                    (
                        v.four_star,
                        v.tier,
                        items.iter().filter(|g| !g.component()).count(),
                        items.len(),
                        std::cmp::Reverse(cell(i)),
                    )
                });
            for &i in &self.sides[side] {
                let v = &mut self.units[i];
                if bonus > 0 && guests & (1 << v.key) != 0 {
                    v.study
                        .get_or_insert_with(Default::default)
                        .personal
                        .inspiration_bonus = bonus;
                }
                if v.key == 55 {
                    v.study.get_or_insert_with(Default::default).personal.violin = true;
                }
                if v.key == 47 {
                    v.study
                        .get_or_insert_with(Default::default)
                        .personal
                        .protected = annie;
                }
                let h = history[side];
                if Some(i) == kobuko {
                    let hp = i32::from(h.and_then(|s| s.heat).unwrap_or_default()) * 75 / 100;
                    v.max += hp;
                    v.hp += hp;
                }
                let initial = if side == 0 { v.cell - 28 } else { 27 - v.cell };
                let previous = h.and_then(|s| s.units.iter().find(|r| r.cell == initial as i32));
                if matches!(v.key, 7 | 48 | 92) {
                    v.study.get_or_insert_with(Default::default);
                }

                if let Some(row) = previous {
                    if let Some(hats) = row.hats {
                        if v.wears(Gear::CappaJuice) {
                            v.artifact_mut().unwrap().hats = hats;
                            v.bonus += i32::from(hats);
                            v.power += i32::from(hats);
                        }
                    }
                    let b = row.boosts;
                    let health = i32::from(b.health) + v.max * i32::from(b.health_pct) / 100;
                    v.max += health;
                    v.hp += health;
                    v.armor += i32::from(b.armor_mr);
                    v.resist += i32::from(b.armor_mr);
                    v.tempo += round(v.stats().speed * i32::from(b.attack_speed));
                    v.power += i32::from(b.ap);
                    v.bonus += i32::from(b.ad);
                    v.regen += i32::from(b.regen);
                    v.amp += 5 * i32::from(b.contract);
                    let model = v.study.get_or_insert_with(Default::default);
                    model.personal.contract = b.contract;
                    if v.key == 92 {
                        model.timers.used = i32::from(row.spent_beats.unwrap_or_default());
                    }
                    let personal = &mut model.personal;
                    personal.colors.clone_from(&row.colors);
                    personal.ribbons = row.ribbon_kills;
                    v.power += i32::from(row.ribbon_kills);
                    personal.sword_takedowns = row.sword_takedowns;
                    personal.fame = row.fame;
                    personal.gold = row.quest_gold.unwrap_or_default();
                }
            }
        }
    }
    pub(super) fn track_impact(&mut self, i: usize, j: usize, actual: i32, blocked: i32) {
        if actual <= 0 && blocked <= 0 {
            return;
        }
        let side = self.side(i);
        self.unique_impact(i, j, actual + blocked);
        if self.teams[side].composer == Some(i) {
            self.teams[side].counters.composer_damage += actual;
        }
        for index in [i, j] {
            let team = self.side(index);
            let u = &mut self.units[index];
            let Some(s) = u.study.as_mut() else {
                continue;
            };
            let v = &mut s.personal;
            if v.inspiration_bonus == 0 {
                continue;
            }
            v.inspiration_hits += 1;
            if v.inspiration_hits.is_multiple_of(8) {
                self.teams[team].counters.inspirations += 1;
                u.bonus += v.inspiration_bonus;
                u.power += v.inspiration_bonus;
            }
        }
    }
    pub(super) fn progress_death(&mut self, side: usize, j: usize) {
        if self.units[j].key == 15 {
            for &i in &self.sides[side] {
                let u = &mut self.units[i];
                if u.key == 47
                    && u.study
                        .as_ref()
                        .is_some_and(|s| s.personal.protected == Some(j))
                {
                    u.berserk(self.now, false);
                }
            }
        }
        if j >= self.ordinary {
            return;
        }
        for &i in &self.sides[1 - side] {
            let u = &mut self.units[i];
            if u.key == 48 && u.victims & (1 << j) != 0 {
                u.study
                    .get_or_insert_with(Default::default)
                    .personal
                    .sword_takedowns += 1;
            }
        }
    }
    pub(super) fn mark_contact(&mut self, h: Hit, j: usize, defeated: bool) {
        let u = &mut self.units[h.src];
        if u.key == 7 && h.trigger == Trigger::Cast && defeated {
            u.study
                .get_or_insert_with(Default::default)
                .personal
                .ribbons += 1;
            u.power += 1;
        }
        if u.key == 44 {
            let mask = 1 << j;
            let marks = &mut u.study.get_or_insert_with(Default::default).personal.marks;
            if *marks & mask != 0 && (h.trigger == Trigger::Cast || defeated) {
                *marks &= !mask;
                u.amp += 8;
            } else if h.trigger == Trigger::Cast && !defeated {
                *marks |= mask;
            }
        }
    }
}
