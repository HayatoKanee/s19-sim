//! Optional seed distributions for identifying ambiguous first events.
//! This command never reads labels and does not change the frozen estimator.
use super::*;
use serde_json::{json, Value};

fn counts(xs: impl IntoIterator<Item = i32>) -> BTreeMap<i32, u32> {
    let mut result = BTreeMap::new();
    for v in xs {
        *result.entry(v).or_default() += 1;
    }
    result
}

impl ActionVotes {
    fn branches(&self, seeds: u32) -> Value {
        let launched = self.launches.len() as u32;
        let waves: Vec<_> = self
            .waves
            .iter()
            .map(|(&cell, wave)| {
                let marks = |marked| {
                    counts(
                        wave.single
                            .iter()
                            .filter_map(|&(n, critical)| (critical == marked).then_some(n)),
                    )
                };
                json!({
                    "cell": cell,
                    "contact_ms": counts(wave.arrivals.iter().copied()),
                    "multiple_packets": wave.arrivals.len()-wave.single.len(),
                    "ordinary": marks(false),
                    "critical": marks(true)
                })
            })
            .collect();
        json!({
            "not_launched": seeds - launched,
            "launch_ms": counts(self.launches.iter().copied()),
            "aims": self.aims,
            "without_opening_target": launched - self.aims.values().sum::<u32>(),
            "recipients": waves
        })
    }
}

pub(in crate::evaluate) fn run(model: Model, bytes: &[u8]) -> Fallible {
    let batch: Batch = serde_json::from_slice(bytes)?;
    let boards = batch.validate(model)?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    let hash = sha(bytes);
    let seeds = batch.seeds;
    for (o, b) in batch.openings.iter().zip(boards) {
        let Votes {
            slots,
            totals,
            votes,
        } = collect(&b, model, seeds);
        let rows: Vec<_> = slots
            .into_iter()
            .zip(totals)
            .map(|((side, cell), v)| {
                json!({
                    "side": side, "cell": cell, "attack": v.attacks.branches(seeds),
                    "cast": v.casts.branches(seeds)
                })
            })
            .collect();
        serde_json::to_writer(
            &mut out,
            &json!({
                "schema":"s19sim-branches/1", "input_sha256":hash, "seeds":seeds, "model":model,
                "id":o.id, "units": rows, "votes": votes
            }),
        )?;
        writeln!(out)?;
    }
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn count_unknown_aims_and_never_turn_multiple_packets_into_single_hits() {
        let mut v = ActionVotes::default();
        for k in [0, 0, 0, 2] {
            v.launch(2, k);
        }
        v.launches.push(750);
        let w = v.waves.entry(0).or_default();
        w.arrivals = vec![750, 750, 1000];
        w.single = vec![(12, false), (23, true)];
        let a = v.branches(6);
        assert_eq!(a["not_launched"], 1);
        assert_eq!(a["without_opening_target"], 1);
        assert_eq!(a["aims"], json!({"0":3,"2":1}));
        assert_eq!(a["launch_ms"], json!({"500":4,"750":1}));
        let r = &a["recipients"][0];
        assert_eq!(r["multiple_packets"], 1);
        assert_eq!(r["contact_ms"], json!({"750":2,"1000":1}));
        assert_eq!(r["ordinary"], json!({"12":1}));
        assert_eq!(r["critical"], json!({"23":1}));
        let x = v.summary(6);
        assert!(x.aim.is_none());
        assert!(x.recipients[0].display.is_none());
    }
}
