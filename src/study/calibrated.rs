//! Opt-in numerical review of the supplied 19.1C model. See docs/calibration-19.1c.md.
//! Timings are quarter seconds. Formulas without isolated recordings stay hypotheses.
/// Before mitigation keep fractional AD / AP scaling and copies of the same
/// projectile in units of 1/10,000 damage, just like the attack ledger.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Amount(i64);
impl Amount {
    pub fn points(value: i32) -> Self {
        Self(i64::from(value) * 10_000)
    }
    pub fn from_parts(points: i32, fraction: i32) -> Self {
        debug_assert!((0..10_000).contains(&fraction));
        Self(Self::points(points).0 + i64::from(fraction))
    }
    fn with_health(self, hp: i32, pct: i32) -> Self {
        Self(self.0 + Self::points(hp).ratio(pct, 100).0)
    }
    pub fn whole(self) -> i32 {
        (self.0 / 10_000) as i32
    }
    pub fn fraction(self) -> i32 {
        (self.0 % 10_000) as i32
    }
    /// Distribute the fractional remainder without changing the total.
    pub fn share(self, index: i32, count: i32) -> Self {
        debug_assert!((0..count).contains(&index));
        Self(self.ratio(index + 1, count).0 - self.ratio(index, count).0)
    }
    /// Periodic spells with an integer tick schedule keep the same whole
    /// points on each tick. Spread the sub-point budget separately.
    pub fn periodic(self, index: i32, count: i32) -> Self {
        debug_assert!((0..count).contains(&index));
        let portion = |n: i32| n * (index + 1) / count - n * index / count;
        Self::from_parts(portion(self.whole()), portion(self.fraction()))
    }
    pub fn ratio(self, numerator: i32, denominator: i32) -> Self {
        Self(self.0 * i64::from(numerator) / i64::from(denominator))
    }
}

impl std::ops::Add for Amount {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0)
    }
}

pub(crate) fn attack(key: usize, tier: usize, original: i32) -> i32 {
    match key {
        // The patch panel and a second reference both show 191 at 3★.
        // The archived 190 is retained as a disputed value in the audit.
        78 => [85, 128, 191][tier],
        _ => original,
    }
}

// Single-source fourth-star panels for costs one and two.
// Keep them separate from the three-tier client table and game legality.
pub(crate) const FOUR_AD: [i32; 33] = [
    150, 120, 90, 126, 135, 195, 135, 90, 203, 135, 165, 135, 150, 30, 101, 150, 150, 152, 120,
    150, 150, 45, 90, 90, 105, 90, 150, 135, 90, 150, 126, 90, 135,
];
const TWO_COST_FOUR_HP: [i32; 18] = [
    4212, 2574, 3510, 2574, 4446, 4446, 3510, 2574, 2574, 2574, 2574, 4446, 3510, 2574, 4446, 2574,
    3276, 2574,
];
pub(crate) fn health(key: usize, client: i32) -> i32 {
    key.checked_sub(15)
        .and_then(|z| TWO_COST_FOUR_HP.get(z))
        .copied()
        .unwrap_or(client)
}

impl super::Model {
    /// Study inputs can explicitly request a reported fourth-star sheet.
    /// This does not increase the shop's supply or combine pieces in game.
    pub fn fourth_sheet(self, key: usize) -> bool {
        self == Self::Calibrated && key < FOUR_AD.len()
    }
}

impl crate::unit::Unit {
    pub(crate) fn ranked(&self, values: [i32; 4]) -> i32 {
        values[if self.four_star { 3 } else { self.tier }]
    }

    pub(crate) fn mixed(&self, ad: [i32; 4], ap: [i32; 4]) -> i32 {
        self.mixed_amount(ad, ap).whole()
    }

    pub(crate) fn mixed_amount(&self, ad: [i32; 4], ap: [i32; 4]) -> Amount {
        let ad_scale = if self.four_star && self.hero {
            super::heroes::fourth(self.key)
        } else if self.four_star {
            FOUR_AD[self.key]
        } else {
            attack(self.key, self.tier, self.stats().ad[self.tier])
        };
        let physical =
            i64::from(self.ranked(ad)) * i64::from(self.attack) * i64::from(self.ad_x2()) * 50
                / i64::from(ad_scale.max(1));
        let magic = i64::from(self.ranked(ap)) * i64::from(self.power) * 100;
        Amount(physical + magic)
    }

    pub(crate) fn reviewed_spell(&self, original: i32) -> Amount {
        let p = self.power;
        match self.key {
            3 => self.mixed_amount([105, 160, 240, 410], [15, 25, 45, 75]),
            11 => self.mixed_amount([245, 370, 590, 1000], [30, 45, 70, 115]),
            17 => self.mixed_amount([180, 270, 450, 800], [60, 90, 135, 230]),
            18 => self.mixed_amount([200, 300, 460, 785], [30, 45, 70, 120]),
            44 => self.mixed_amount([175, 265, 450, 0], [25, 35, 60, 0]),
            48 => self.mixed_amount([26, 40, 63, 0], [3, 5, 7, 0]),
            89 => self.mixed_amount([125, 190, 1000, 0], [30, 45, 500, 0]),
            73 => self.mixed_amount([315, 475, 3000, 0], [60, 90, 300, 0]),
            27 => self.mixed_amount([210, 315, 475, 810], [30, 45, 70, 115]),
            30 => self.mixed_amount([310, 470, 700, 1190], [40, 60, 90, 150]),
            29 => self
                .mixed_amount([100, 145, 240, 300], [0; 4])
                .with_health(self.max, 8),
            31 => Amount::points(self.ranked([550, 825, 1160, 1975])).ratio(p, 100),
            32 => self.mixed_amount([270, 410, 620, 1060], [30, 40, 60, 100]),
            13 => Amount::points(self.ranked([155, 235, 355, 600])).ratio(p, 100),
            15 => Amount::points(self.ranked([80, 120, 180, 305])).ratio(p, 100),
            39 | 46 => Amount::points(self.stats().power[self.tier]).ratio(p, 100),
            _ if self.four_star => {
                let value = match self.key {
                    0 => 345,
                    2 => 1525,
                    6 => 460,
                    7 => 825,
                    14 => 2000,
                    20 => 460,
                    21 => 816,
                    22 => 1700,
                    25 => 1150,
                    26 => 600,
                    28 => 1970,
                    _ => return Amount::points(original),
                };
                Amount::points(value).ratio(p, 100)
            }
            _ => Amount::points(original),
        }
    }
}

/// Total budget per secondary recipient, before resistance. Preserve the
/// primary packet's amplification and critical outcome without another draw.
pub(crate) fn secondary(key: usize, tier: usize, actual: Amount, primary: i32) -> Option<Amount> {
    let budget = match key {
        13 => [70, 105, 160],
        39 => [90, 135, 215],
        43 => [36, 54, 86].map(|n| n * 4),
        46 => [110, 165, 265],
        _ => return None,
    };
    Some(actual.ratio(budget[tier], primary))
}

pub(crate) fn control(key: usize, tier: usize, original: i32) -> i32 {
    match key {
        50 => [6, 7, 32][tier],
        77 => [4, 4, 40][tier],
        93 => [8, 8, 120][tier],
        _ => original,
    }
}

pub(crate) fn shield_ticks(key: usize, tier: usize, periodic: bool) -> i32 {
    match key {
        87 => 8,
        92 => [12, 12, 40][tier],
        93 if periodic => [12, 12, 40][tier],
        93 => [20, 20, 40][tier],
        _ => 16,
    }
}

pub(crate) fn durability(base: i32, missing: i32, maximum: i32) -> (i32, i32) {
    // The upper end of the six-member range is 48. The linear ramp
    // and the exact point at which it caps are not independently known.
    let span = if base == 35 { 13 } else { 7 };
    let ramp =
        (i64::from(span) * i64::from(missing.max(0)) * 10_000 / i64::from(maximum.max(1))) as i32;
    (base + ramp / 10_000, ramp % 10_000)
}
