//! Recompute the diagnostic ledger independently of the engine's mitigation
//! implementation. This checks accounting, not agreement with live matches.
use super::{damage, sha, Batch, Checked, Deployment, Model, Random};
use s19sim::combat::{Contact, DamageRecord, School, Trigger};
use serde_json::{json, Value};
use std::collections::BTreeMap;

type Counts = BTreeMap<&'static str, u64>;
fn count(stats: &mut Counts, key: &'static str, yes: bool) {
    if yes {
        *stats.entry(key).or_default() += 1;
    }
}
fn gcd(mut x: i128, mut y: i128) -> i128 {
    while y != 0 {
        (x, y) = (y, x % y);
    }
    x.abs().max(1)
}
#[derive(Clone, Copy)]
struct Fraction(i128, i128);
impl Fraction {
    fn ratio(n: i128, d: i128) -> Self {
        let g = gcd(n, d);
        Self(n / g, d / g)
    }
    fn scale(self, n: i128, d: i128) -> Checked<Self> {
        // Cancel common factors before multiplying independent reductions.
        let a = gcd(self.0, d);
        let b = gcd(self.1, n);
        let numerator = (self.0 / a)
            .checked_mul(n / b)
            .ok_or("audit numerator overflow")?;
        let denominator = (self.1 / b)
            .checked_mul(d / a)
            .ok_or("audit denominator overflow")?;
        Ok(Self::ratio(numerator, denominator))
    }
    fn block(self, flat: i32) -> Self {
        Self((self.0 - self.1 * i128::from(flat)).max(self.1), self.1)
    }
    fn whole(self) -> i128 {
        self.0 / self.1
    }
    fn add(self, other: Self) -> Self {
        let g = gcd(self.1, other.1);
        Self::ratio(
            self.0 * (other.1 / g) + other.0 * (self.1 / g),
            self.1 * (other.1 / g),
        )
    }
}

fn packet(h: &DamageRecord, stats: &mut Counts) -> Checked<Fraction> {
    let c = h.contact;
    count(
        stats,
        match h.school {
            School::Physical => "physical",
            School::Magic => "magic",
            School::True => "true",
        },
        true,
    );
    for (name, n) in [
        ("flat_block", h.flat_block),
        ("absorbed", c.absorbed),
        ("overkill", c.overkill),
        ("deferred", h.deferred),
        ("transferred", h.transferred),
        ("penetration_pct", h.penetration_pct),
        ("reduction_pct", h.reduction_pct),
        ("critical", i32::from(h.critical)),
        ("alternative_delta", h.alternative_delta),
        ("before_defense_fraction_1e6", h.before_defense_fraction_1e6),
        ("packet_fraction_1e4", h.packet_fraction_1e4),
        ("trait_bonus_fraction_1e4", h.trait_bonus_fraction_1e4),
    ] {
        count(stats, name, n != 0)
    }
    count(
        stats,
        "both",
        h.penetration_pct != 0 && h.reduction_pct != 0,
    );
    if !(0..1_000_000).contains(&h.before_defense_fraction_1e6)
        || !(0..10_000).contains(&h.packet_fraction_1e4)
        || !(0..10_000).contains(&h.trait_bonus_fraction_1e4)
    {
        return Err("fractional part out of bounds".into());
    }
    let raw = Fraction::ratio(
        i128::from(h.before_defense) * 1_000_000 + i128::from(h.before_defense_fraction_1e6),
        1_000_000,
    );
    let sources = h.durability_sources;
    let parts = [
        sources.trait_bonus,
        sources.role,
        sources.heartsteel,
        sources.steadfast,
        sources.visage,
        sources.bramble,
        sources.ability,
        sources.artifact,
        sources.ensemble,
        sources.augment,
    ];
    if parts.iter().sum::<i32>() != h.durability_pct {
        return Err("durability components do not reconcile".into());
    }
    if h.school == School::True
        && (h.trait_bonus_fraction_1e4 != 0
            || h.resistance != 0
            || h.reduction_pct != 0
            || h.penetration_pct != 0
            || h.flat_block != 0
            || h.durability_pct != 0
            || raw.0 != i128::from(h.packet) * raw.1)
    {
        return Err("true damage has a defense modifier".into());
    }
    let defense = Fraction::ratio(i128::from(h.resistance.max(0)), 1)
        .scale(i128::from(100 - h.reduction_pct), 100)?
        .scale(i128::from(100 - h.penetration_pct), 100)?;
    if h.effective_resistance != defense.0 as f64 / defense.1 as f64 {
        return Err("effective resistance differs".into());
    }
    let mitigated = raw.scale(100 * defense.1, 100 * defense.1 + defense.0)?;
    let mut multiplied = mitigated;
    let mut total_pct = 0i128;
    for (i, component) in parts.into_iter().enumerate() {
        let extra = if i == 0 {
            h.trait_bonus_fraction_1e4
        } else {
            0
        };
        let pct = i128::from(component) * 10_000 + i128::from(extra);
        if pct != 0 {
            multiplied = multiplied.scale(1_000_000 - pct, 1_000_000)?;
        }
        total_pct += pct;
    }
    if multiplied.block(h.flat_block).whole() != i128::from(h.alternative_damage)
        || h.alternative_delta != h.alternative_damage - c.displayed
    {
        return Err("multiplicative counterfactual differs".into());
    }
    let result = mitigated
        .scale(1_000_000 - total_pct, 1_000_000)?
        .block(h.flat_block);
    let parts = [c.hp_lost, c.absorbed, c.overkill, h.deferred, h.transferred];
    let settled = parts.iter().copied().map(i128::from).sum::<i128>();
    if parts.iter().any(|&v| v < 0)
        || result.whole() != settled
        || settled != i128::from(h.after_defense)
        || h.after_defense != c.displayed
    {
        return Err(format!(
            "settled {settled}, expected {}, displayed {}",
            result.whole(),
            c.displayed
        )
        .into());
    }
    Ok(result)
}

fn contact(h: &Contact) -> (i32, i32, usize, usize, Trigger, i32, i32, i32, i32) {
    (
        h.launched,
        h.tick,
        h.source,
        h.target,
        h.trigger,
        h.displayed,
        h.absorbed,
        h.hp_lost,
        h.overkill,
    )
}

fn check(d: &Deployment, seed: u32, stats: &mut Counts) -> Checked<()> {
    let model = Model::Calibrated;
    let (observed, log) = d.trace(model, seed);
    let (result, hits) = d
        .battle()
        .explain_damage(&mut Random::seed(&[seed]), model, d.inputs());
    if (observed.signed, observed.ticks) != (result.signed, result.ticks) {
        return Err("outcome differs between measure and explain-damage".into());
    }
    let frame = observed.frames.last().ok_or("missing final frame")?;
    let mut totals = vec![(0i64, 0i64); frame.len()];
    let mut casts = BTreeMap::<_, Vec<(usize, Fraction)>>::new();
    let mut shots = log.contacts.iter();
    for (n, h) in hits.iter().enumerate() {
        let value = packet(h, stats).map_err(|e| format!("packet {n}: {e}"))?;
        let c = h.contact;
        if c.trigger != Trigger::Effect && shots.next().map(contact) != Some(contact(&c)) {
            return Err(format!("packet {n}: contact order or values differ").into());
        }
        totals.get_mut(c.source).ok_or("bad source")?.0 += i64::from(c.hp_lost);
        totals.get_mut(c.target).ok_or("bad target")?.1 += i64::from(c.absorbed);
        if c.trigger == Trigger::Cast {
            casts
                .entry((
                    c.source,
                    c.target,
                    c.launched,
                    c.tick,
                    h.school as u8,
                    h.effective_resistance.to_bits(),
                ))
                .or_default()
                .push((n, value));
        }
    }
    if shots.next().is_some() {
        return Err("extra contacts".into());
    }
    for (i, ((dealt, blocked), row)) in totals.into_iter().zip(frame).enumerate() {
        if (dealt, blocked) != (i64::from(row.2), i64::from(row.7)) {
            return Err(
                format!("actor {i}: frame differs from damage totals {dealt}/{blocked}").into(),
            );
        }
    }
    let mut groups = casts
        .into_values()
        .filter(|v| v.len() > 1)
        .collect::<Vec<_>>();
    groups.sort_by_key(|g| g[0].0);
    let expected = groups
        .iter()
        .map(|g| {
            let indices = g.iter().map(|(n, _)| *n).collect::<Vec<_>>();
            let whole = g.iter().map(|(_, v)| v.whole()).sum::<i128>();
            let grouped = g
                .iter()
                .fold(Fraction(0, 1), |acc, (_, v)| acc.add(*v))
                .whole();
            count(stats, "same_tick_casts", true);
            let difference = stats.entry("display_difference").or_default();
            *difference += u64::from(whole != grouped);
            json!({"indices":indices,"sum_of_displays":whole,"display_if_grouped":grouped})
        })
        .collect::<Vec<_>>();
    if serde_json::to_value(damage::groups(&hits))? != Value::Array(expected) {
        return Err("same-tick projectile grouping differs".into());
    }
    Ok(())
}

pub(super) fn run(bytes: &[u8], seeds: u32) -> Checked<Value> {
    if seeds == 0 {
        return Err("at least one seed required".into());
    }
    let mut batch: Batch =
        serde_json::from_slice(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes))?;
    batch.seeds = seeds;
    let boards = batch.validate(Model::Calibrated)?;
    let mut stats = Counts::new();
    for (opening, d) in batch.openings.iter().zip(&boards) {
        for seed in 0..seeds {
            check(d, seed, &mut stats).map_err(|e| format!("{} seed {seed}: {e}", opening.id))?;
        }
    }
    Ok(json!({"sha256":sha(bytes),"battles":u64::from(seeds)*boards.len() as u64,"counts":stats}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rational_checker_rejects_modified_packet() {
        let bytes = include_bytes!("../../examples/resistance.json");
        assert!(run(bytes, 0).is_err());
        assert_eq!(run(bytes, 2).unwrap()["battles"], 2);
        let batch: Batch = serde_json::from_slice(bytes).unwrap();
        let d = &batch.validate(Model::Calibrated).unwrap()[0];
        let (_, mut hits) =
            d.battle()
                .explain_damage(&mut Random::seed(&[0]), Model::Calibrated, d.inputs());
        let h = &mut hits[0];
        h.contact.hp_lost += 1;
        assert!(packet(h, &mut Counts::new()).is_err());
        h.contact.hp_lost -= 1;
        h.effective_resistance += 0.0001;
        assert!(packet(h, &mut Counts::new()).is_err());
    }
}
