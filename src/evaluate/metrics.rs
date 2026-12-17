//! Descriptive thresholds. Observations from the same combat are correlated.
//! No per-seed estimate is counted as an independent observation.
use serde_json::{json, Value};

#[derive(Default)]
pub(super) struct Matches {
    pub total: u32,
    correct: u32,
    unresolved: u32,
}
impl Matches {
    pub fn add<T: Eq>(&mut self, actual: T, predicted: Option<T>) {
        self.total += 1;
        self.unresolved += u32::from(predicted.is_none());
        self.correct += u32::from(predicted == Some(actual));
    }
    fn meets(&self, minimum: u32) -> Option<bool> {
        (self.total != 0 && self.unresolved == 0)
            .then(|| u64::from(self.correct) * 100 >= u64::from(self.total) * u64::from(minimum))
    }
    pub fn score(&self, minimum: u32) -> Value {
        json!({
            "labels":self.total, "correct":self.correct, "unresolved":self.unresolved,
            "percent":(self.total>0).then(||100.*f64::from(self.correct)/f64::from(self.total)),
            "minimum_percent":minimum,
            "observed_threshold_met":self.meets(minimum),
        })
    }
}

#[derive(Default)]
pub(super) struct Errors {
    total: u32,
    predicted: u32,
    sum: f64,
    maximum: f64,
}
impl Errors {
    pub fn add(&mut self, error: Option<f64>) {
        self.total += 1;
        if let Some(err) = error {
            self.predicted += 1;
            self.sum += err.abs();
            self.maximum = self.maximum.max(err.abs());
        }
    }
    pub fn score(&self, limit: f64) -> Value {
        let mean = (self.predicted > 0).then(|| self.sum / f64::from(self.predicted));
        json!({
            "labels":self.total, "predicted":self.predicted, "unresolved":self.total-self.predicted,
            "mean_absolute_error":mean, "max_absolute_error":(self.predicted>0).then_some(self.maximum),
            "limit":limit,
            "observed_threshold_met":mean.filter(|_|self.predicted==self.total).map(|m| m<=limit),
        })
    }
}

#[derive(Default)]
pub(super) struct Metrics {
    pub openings: u32,
    pub slots: u32,
    pub positions: Matches,
    pub movers: Matches,
    pub endpoint: Matches,
    pub full_routes: Matches,
    pub moving_routes: Matches,
    pub resets: Errors,
    pub isolated: Errors,
    pub displays: Errors,
    pub impact_time: Errors,
    pub attacks: Matches,
    pub casts: Matches,
    pub aims: Matches,
    pub recipients: Matches,
    pub wins: Matches,
}
impl Metrics {
    pub fn report(&self) -> Value {
        let mut winner = self.wins.score(85);
        if self.wins.total != self.openings {
            winner["observed_threshold_met"] = Value::Null;
        }
        // An abundance of stationary units can hide a systematic movement error.
        // Show the components separately and check both movers and endpoints.
        let path = (|| {
            let all = self.positions.meets(95)?;
            let moving = self.movers.meets(95)?;
            let end = self.endpoint.meets(95)?;
            self.moving_routes.meets(95)?;
            Some(all && moving && end)
        })();
        json!({
            "openings":self.openings,
            "opening_units":self.slots,
            "positions":self.positions.score(95),
            "path_and_position":{
                "observed_threshold_met":path, "minimum_percent":95,
                "requires":["positions","movers","endpoints_2s"],
                "coverage":"Requires a complete sampled moving route. Unresolved positions prevent a pass."
            },
            "position_slots":u64::from(self.slots)*4,
            "movers":self.movers.score(95),
            "endpoints_2s":self.endpoint.score(95),
            "complete_routes":self.full_routes.score(95),
            "complete_moving_routes":self.moving_routes.score(95),
            "first_cast_mae_ms":self.resets.score(250.),
            "isolated_damage_mape_percent":self.isolated.score(5.),
            "primary_target":self.aims.score(90),
            "attack_target":self.attacks.score(90),
            "cast_target":self.casts.score(90),
            "winner":winner,
            "diagnostics":{
                "recipients":self.recipients.score(90),
                "display_mape_percent":self.displays.score(5.),
                "impact_mae_ms":self.impact_time.score(250.),
            },
        })
    }
}
