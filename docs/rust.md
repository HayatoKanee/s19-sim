# Rust simulator

The workspace contains the numerical library and CLI in the root package, plus the optional [s19view](../viewer) report exporter. The root package is the default member. Its binary does not link the image bundle. Both binaries use the same pinned rules and replay verifier.

## Build

```sh
cargo build --release --locked
cargo build --release --locked -p s19view
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked --release
```

The first build needs the crates in Cargo.lock. Add `--offline` with a populated Cargo cache. Runtime is offline. On the original workstation, [cargo-local.ps1](../tools/cargo-local.ps1) selects the preinstalled local toolchain and writes binaries under `local/target`. A normal checkout uses `target` unless you configure a different target directory.

## Match profiles

| Purpose | No trace | Decision trace | Every frame |
| --- | --- | --- | --- |
| Season experiment | `season` | `season-compact` | `season-trace` |
| Client-v4 regression | `run` | `compact` | `trace` |

Supply a signed 64-bit seed and `baseline`, `hold` or `random`. Season commands accept an optional path to [lobby inputs](../examples/season-19.1c.json). With no path the command samples from the pinned tables. The season and client-v4 models have distinct contracts and random streams. `replay [FILE]` reads the version from the trace and accepts stdin when FILE is omitted. The [viewer guide](usage.md) explains optional image loading and timeline controls.

Both `Config::tables()` and `Config::default()` use `season::lobby::Profile::SharedOrbsV2`. The first samples missing events. The second uses recorded inputs, drawing missing base bundles only for stages 1 and 2. To reproduce a run from the previous engine, set `config.profile = Profile::PerSeatV1` or supply `"profile": "season-19.1c"` in its options file.

In season JSONL, `experiment` is the sole profile identifier. `options.loot_rows` contains only the supplied rows. The v2 header also stores the four resolved `shared_loot_rows`, with `null` for a stage without a modeled payout. The verifier recomputes these from the seed and options. Pass the original config to `replay::season_header` and keep the header outside policy observations.

A Rust driver can run a full game without an intermediate file.

```rust
use s19sim::{game::{Capture, Game, Policy}, season::lobby::Config};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut game = Game::season(19, Config::tables())?;
    while game.outcome().is_none() {
        let actions = game.ready().into_iter()
            .map(|i| game.choose(i, Policy::Baseline))
            .collect::<Vec<_>>();
        game.step(&actions, Capture::None)?;
    }
    Ok(())
}
```

Replace the policy with a function of `observation` to train or evaluate an agent. Keep labels and post-round settlements out of policy input. The planning observation precedes the action. Artwork, translations and interface state live exclusively in the viewer.

## Numerical opening studies

A batch contains a patch, draw count and one or more unique openings. The [resistance](../examples/resistance.json) and [bias and instrument](../examples/bias-and-instruments.json) examples are synthetic. Use `calibrated` for named gear and seasonal choices. The other comparison modes are `client-v4`, `approach` and `cadence`.

- `sample MODEL INPUT` reports aggregate outcomes without allocating frame histories.
- `measure MODEL INPUT` writes a JSON line per opening and seed in input order.
- `explain-damage MODEL INPUT SEED` exposes per-hit calculations. `verify-damage INPUT [COUNT]` cross-checks the calibrated ledger.
- `forecast MODEL INPUT NEWFILE` freezes the prediction before labels arrive. `assess NEWFILE SHA256 LABELS` verifies that digest and scores the labeled subset. A digest detects edits. Establish independence by documenting when the openings were selected and withholding outcomes until prediction.
- `catalog`, `odds`, `loot` and `carousel` list pinned numerical schedules. Item and augment IDs are one-based. Numeric unit keys are zero-based.

## Throughput

Use `cargo build --profile training --locked` for the longer thin-LTO build. On this Windows workstation, the training binary gave the following single-thread medians across five repetitions per command. Timings are workload dependent. The capture path was off. The two fight commands use neutral 8 versus 8 inputs without gear.

| Command after `target/training/s19sim` | Throughput |
| --- | ---: |
| `bench 19 100` | 74.15 client-v4 games/s |
| `bench-season 19 100` | 38.27 Season v2 games/s |
| `bench-combat 19 4000` | 6,249 client-v4 fights/s |
| `bench-calibrated 19 4000` | 4,367 calibrated fights/s |

The five Season v2 runs each completed 122,955 decisions with checksum 16,085. Compare the same command, input, profile, build and machine. Each command emits elapsed seconds, decisions, ticks and a checksum alongside throughput. Additional combat effects and longer fights change the workload. See [verification scope](status-19.1c.md) for the distinction between numerical parity and independent evidence.
