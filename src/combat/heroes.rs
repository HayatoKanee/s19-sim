//! Per-copy hero augments. Cast decisions read only the current board.
//! Jump arrivals run after the movement phase like other teleports.
use super::{hits::Motion, *};
use crate::{grid::center, study::calibrated::Amount};

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Technique {
    #[default]
    None,
    Bite,
    Storm,
    Lightning,
    Leap,
    Rescue,
    Punch(u8),
}

impl Fight {
    pub(super) fn hero_tick(&mut self) {
        let t = self.now;
        for n in 0..self.ordinary {
            let i = self.order[n];
            let u = &self.units[i];
            if !u.hero || u.hp <= 0 {
                continue;
            }
            let side = self.side(i);
            if t == 0 {
                let mount = if u.key == 15 {
                    self.sides[side]
                        .iter()
                        .copied()
                        .filter(|&k| self.units[k].key == 47)
                        .max_by_key(|&k| {
                            let v = &self.units[k];
                            (v.four_star, v.tier, v.max, v.tie)
                        })
                } else {
                    None
                };
                let on_watch = u.key == 29
                    && self.sides[side]
                        .iter()
                        .any(|&k| k != i && self.units[k].hp > 0);
                let form = &mut self.units[i]
                    .study
                    .get_or_insert_with(Default::default)
                    .form;
                form.mounted = mount;
                form.resting = on_watch;
                continue;
            }
            if u.key == 15 {
                if let Some(k) = u.study.as_ref().and_then(|s| s.form.mounted) {
                    if self.units[k].hp == 0 {
                        self.units[i].study.as_mut().unwrap().form.mounted = None;
                    } else if t % 4 == 0 {
                        self.units[i].power += 4;
                    }
                }
            } else if u.key == 29 && u.study.as_ref().is_some_and(|s| s.form.resting) {
                let friend = self.sides[side]
                    .iter()
                    .copied()
                    .filter(|&k| k != i && self.units[k].hp > 0)
                    .min_by_key(|&k| {
                        let v = &self.units[k];
                        (i64::from(v.hp) * 1_000_000 / i64::from(v.max), v.tie)
                    });
                if friend.is_some_and(|k| self.units[k].hp * 5 >= self.units[k].max * 3) {
                    if t % 4 == 0 {
                        self.units[i].bonus += 9;
                    }
                    continue;
                }
                let shield = u.ranked([200, 300, 600, 900]) * u.power / 100;
                let raw = u.mixed_amount([120, 180, 270, 460], [0; 4]);
                self.units[i].study.as_mut().unwrap().form.resting = false;
                if let Some(k) = friend {
                    self.units[k].protect_for(shield, t, 24);
                    if let Some(&j) = self.nearest(k, &self.available(1 - side)).first() {
                        self.units[i].action_lock = t + 2;
                        self.units[i].action = "rescue";
                        self.queue(
                            Hit {
                                technique: Technique::Rescue,
                                ..Hit::new(i, j, 0, false).with_amount(raw)
                            },
                            1,
                        );
                    }
                }
            }
        }
    }
    pub(super) fn protected_rider(&self, i: usize) -> bool {
        self.units[i].hero
            && self.units[i].key == 15
            && self.units[i]
                .study
                .as_ref()
                .and_then(|s| s.form.mounted)
                .is_some_and(|k| self.units[k].hp > 0)
    }
    fn can_leap(&self, i: usize, j: usize) -> bool {
        self.dist(i, j) <= 4
            && self
                .landing(i, j)
                .is_some_and(|p| crate::grid::DIST[self.units[i].cell][p] <= 3)
    }
    pub(super) fn hero_target(&self, i: usize, j: usize, foes: &[usize]) -> usize {
        let close = foes.iter().copied().filter(|&k| self.dist(i, k) <= 3);
        match self.units[i].key {
            4 => close
                .max_by_key(|&k| {
                    (
                        radius(self.units[i].cell, self.units[k].cell),
                        self.units[k].tie,
                    )
                })
                .unwrap_or(j),
            // The limit is on travel. A target four hexes away can
            // still have an adjacent, unoccupied landing within three.
            6 => foes
                .iter()
                .copied()
                .filter(|&k| self.can_leap(i, k))
                .min_by_key(|&k| {
                    let v = &self.units[k];
                    let marks = v.study.as_ref().map_or(0, |s| {
                        s.form
                            .dust
                            .iter()
                            .filter(|&&(owner, until)| owner == i && until > self.now)
                            .count()
                    });
                    (marks, self.dist(i, k), v.tie)
                })
                .unwrap_or(j),
            _ => j,
        }
    }
    fn bite(&mut self, i: usize, j: usize, repeat: bool, critical: bool) {
        let u = &self.units[i];
        let mut raw = Amount::points(u.ranked([250, 375, 600, 960])).ratio(u.power, 100);
        if self.units[j].stats().role == Role::Tank {
            raw = raw.ratio(130, 100);
        }
        if repeat {
            raw = raw.ratio(70, 100);
        }
        if critical {
            raw = raw.ratio(u.crit_percent(), 100);
        }
        let delay = if repeat { 2 } else { u.stats().delay };
        if self.now + delay <= LIMIT {
            self.pending[(self.now + delay) as usize].push(Hit {
                technique: Technique::Bite,
                trigger: Trigger::Cast,
                launch: self.now,
                critical,
                motion: if repeat {
                    Motion::Teleport
                } else {
                    Motion::None
                },
                tracking: repeat,
                ..Hit::new(i, j, 0, true).with_amount(raw)
            });
        }
    }
    pub(super) fn hero_cast(&mut self, i: usize, j: usize, foes: &[usize]) {
        let critical = self.spell_roll(i);
        let u = &self.units[i];
        let delay = u.stats().delay;
        let apply = |raw: Amount| {
            if critical {
                raw.ratio(u.crit_percent(), 100)
            } else {
                raw
            }
        };
        let ap = |values| apply(Amount::points(u.ranked(values)).ratio(u.power, 100));
        let hit = |target, raw, magic, technique| Hit {
            critical,
            technique,
            ..Hit::new(i, target, 0, magic).with_amount(raw)
        };
        match u.key {
            0 => self.bite(i, j, false, critical),
            4 => self.queue(hit(j, ap([25, 35, 60, 100]), true, Technique::Storm), delay),
            6 => self.queue(hit(j, ap([20, 30, 45, 80]), true, Technique::Leap), delay),
            8 => {
                let count = 2 + u.casts;
                self.units[i].study.as_mut().unwrap().form.axes = count;
            }
            9 => {
                let mut raw = u.mixed_amount([305, 460, 735, 1250], [50, 75, 115, 195]);
                if u.selected() && self.units[j].stats().role == Role::Tank {
                    raw = raw + Amount::points(u.ranked([305, 460, 735, 1250])).ratio(45, 100);
                }
                self.queue(
                    hit(j, apply(raw), false, Technique::Punch(u.cell as u8)),
                    delay,
                );
            }
            15 => {
                let first = ap([190, 285, 475, 810]);
                let splash = ap([60, 90, 145, 230]);
                let mut others = foes
                    .iter()
                    .copied()
                    .filter(|&k| k != j && self.dist(j, k) <= 1)
                    .collect::<Vec<_>>();
                others.sort_by_key(|&k| (self.dist(i, k), self.units[k].tie));
                self.queue(hit(j, first, true, Technique::None), delay);
                for k in others.into_iter().take(2) {
                    self.queue(hit(k, splash, true, Technique::None), delay);
                }
            }
            29 => {
                let raw = apply(u.mixed_amount([50, 75, 130, 225], [0; 4]));
                for step in 0..6 {
                    self.queue(hit(j, raw, false, Technique::None), 1 + step);
                }
            }
            _ => unreachable!("unregistered hero"),
        }
    }

    pub(super) fn hero_arrival(&mut self, h: Hit) -> Vec<Hit> {
        let (i, t) = (h.src, self.now);
        let mut j = h.dst;
        if self.units[i].hp <= 0 {
            return vec![];
        }
        let mut foes = self.available(1 - self.side(i));
        if !foes.contains(&j)
            || h.technique == Technique::Leap && !self.can_leap(i, j)
            || h.technique == Technique::Storm && self.dist(i, j) > 3
        {
            let nearby = foes.clone();
            match h.technique {
                Technique::Leap => foes.retain(|&k| self.can_leap(i, k)),
                Technique::Storm => foes.retain(|&k| self.dist(i, k) <= 3),
                _ => (),
            }
            if foes.is_empty() {
                return vec![];
            }
            j = self.hero_target(i, self.nearest(i, &foes)[0], &foes);
            foes = nearby;
        }
        let start = self.units[i].cell;
        let goal = self.units[j].cell;
        self.land(i, j);
        let mut hits = Vec::new();
        for k in foes {
            let in_range = match h.technique {
                Technique::Storm => {
                    k == j || self.dist(i, k) <= 1 || ray(start, goal, self.units[k].cell).is_some()
                }
                Technique::Leap => self.dist(i, k) <= 1,
                Technique::Rescue => self.dist(i, k) <= 3,
                _ => false,
            };
            if !in_range {
                continue;
            }
            hits.push(Hit {
                dst: k,
                technique: Technique::None,
                ..h
            });
            if h.technique == Technique::Rescue {
                continue;
            }
            let u = &self.units[i];
            let mut amount = Amount::points(u.ranked(if h.technique == Technique::Storm {
                [90, 135, 215, 370]
            } else {
                [215, 325, 500, 850]
            }))
            .ratio(u.power, 100);
            if h.critical {
                amount = amount.ratio(u.crit_percent(), 100);
            }
            if h.technique == Technique::Storm {
                let extra = u.study.as_ref().map_or(0, |s| s.form.lightning);
                if t < LIMIT {
                    let q = &mut self.pending[t as usize + 1];
                    q.push(Hit {
                        technique: Technique::Lightning,
                        dst: k,
                        ..h.with_amount(amount)
                    });
                    if extra > 0 {
                        q.push(Hit {
                            technique: Technique::Lightning,
                            dst: k,
                            raw: extra,
                            remainder: 0,
                            school: School::True,
                            no_mana: true,
                            critical: false,
                            ..h
                        });
                    }
                }
            } else {
                let marks = &mut self.units[k]
                    .study
                    .get_or_insert_with(Default::default)
                    .form
                    .dust;
                marks.retain(|&(_, until)| until > t);
                marks.push((i, t + 64));
                for n in 1..=16 {
                    let Some(q) = self.pending.get_mut((t + 4 * n) as usize) else {
                        break;
                    };
                    q.push(Hit {
                        dst: k,
                        technique: Technique::None,
                        ..h.with_amount(amount.periodic(n - 1, 16))
                    });
                }
            }
        }
        hits
    }

    pub(super) fn hero_kill(&mut self, h: Hit, j: usize) {
        let (t, i) = (self.now, h.src);
        if self.units[i].hp <= 0 || t >= LIMIT {
            return;
        }
        let side = self.side(j);
        match h.technique {
            Technique::Bite => {
                let Some(k) = self
                    .available(side)
                    .into_iter()
                    .filter(|&k| self.dist(i, k) <= 4)
                    .min_by_key(|&k| (self.units[k].hp, self.units[k].tie))
                else {
                    return;
                };
                self.units[i].recovery = t + 2;
                self.units[i].action_lock = t + 3;
                self.bite(i, k, true, h.critical);
            }
            Technique::Lightning => {
                self.teams[1 - side].counters.lightning_kills += 1;
                self.units[i]
                    .study
                    .get_or_insert_with(Default::default)
                    .form
                    .lightning += 2;
            }
            Technique::Punch(origin) => {
                let start = origin as usize;
                let from = self.units[j].cell;
                let (x, y) = center(start);
                let (a, b) = center(from);
                let (dx, dy) = (a - x, b - y);
                let mut path = self
                    .available(side)
                    .into_iter()
                    .filter_map(|k| {
                        let (c, d) = center(self.units[k].cell);
                        let (rx, ry) = (c - a, d - b);
                        let along = dx * rx + 3 * dy * ry;
                        (along > 0 && 3 * (dx * ry - dy * rx).pow(2) <= radius(start, from))
                            .then_some((along, self.units[k].tie, k))
                    })
                    .collect::<Vec<_>>();
                path.sort_unstable();
                // Each enemy crossed by the knockback is hit, even if the
                // nearest one survives. Only a kill starts another ray.
                for (_, _, k) in path {
                    let raw = self.units[i].mixed_amount([100, 150, 240, 410], [0; 4]);
                    self.pending[t as usize + 1].push(Hit {
                        launch: t,
                        src: i,
                        dst: k,
                        raw: raw.whole(),
                        remainder: raw.fraction(),
                        trigger: Trigger::Cast,
                        technique: Technique::Punch(from as u8),
                        ..Default::default()
                    });
                }
            }
            _ => (),
        }
    }
}
