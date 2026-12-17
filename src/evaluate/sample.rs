//! Aggregate ordinary numerical openings without constructing replay data.
use super::*;
use std::cmp::Ordering;

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
struct Tally {
    left: u32,
    draw: u32,
    right: u32,
    ticks: u64,
    signed_sum: i64,
}

impl Tally {
    fn add(&mut self, result: &ResultData) {
        match result.signed.cmp(&0) {
            Ordering::Less => self.right += 1,
            Ordering::Equal => self.draw += 1,
            Ordering::Greater => self.left += 1,
        }
        self.ticks += result.ticks as u64;
        self.signed_sum += i64::from(result.signed);
    }
}

fn sample(d: &Deployment, model: Model, seeds: u32) -> Tally {
    let mut counts = Tally::default();
    let fight = d.battle();
    let inputs = d.inputs();
    for seed in 0..seeds {
        let result = fight.resolve_opening(&mut Random::seed(&[seed]), model, inputs);
        counts.add(&result);
    }
    counts
}

pub(super) fn run(model: Model, batch: &Batch, boards: &[Deployment]) -> Fallible {
    let counts = batch
        .openings
        .iter()
        .zip(boards)
        .map(|(o, d)| (o.id.as_str(), sample(d, model, batch.seeds)))
        .collect::<std::collections::BTreeMap<_, _>>();
    serde_json::to_writer(io::stdout().lock(), &counts)?;
    println!();
    Ok(())
}

#[test]
fn sampled_and_observed_outcomes_match_in_each_profile() {
    let input = include_str!("../../examples/bias-and-instruments.json");
    let batch: Batch = serde_json::from_str(input).unwrap();
    let mut baseline: Batch = serde_json::from_str(input).unwrap();
    let o = &mut baseline.openings[0];
    o.left_heart_bias = Some(9);
    o.left_second_bias = None;
    o.right_band.clear();
    for model in [
        Model::ClientV4,
        Model::Approach,
        Model::Cadence,
        Model::Calibrated,
    ] {
        let source = if model == Model::Calibrated {
            &batch
        } else {
            &baseline
        };
        for d in source.validate(model).unwrap() {
            let mut observed = Tally::default();
            for seed in 0..32 {
                let (res, _) = d.trace(model, seed);
                observed.add(&res);
            }
            assert_eq!(sample(&d, model, 32), observed);
        }
    }
}
