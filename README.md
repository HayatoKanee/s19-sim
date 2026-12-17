# tft-s19-sim

A deterministic Rust simulator for eight-player Set 19 experiments. Simulate a match, replay a decision or inspect a single damage packet in **PoroSight**, the optional offline viewer.

[Quick start](#replay-this-fight) · [Replay controls](docs/usage.md) · [Evidence and limits](docs/status-19.1c.md) · [Rust API](docs/rust.md) · [中文](docs/zh.md)

![PoroSight replay of round 4-1 showing Ziggs' mana, targeting line, items, attack timing and damage](docs/replay.gif)

**Round 4-1 · Seed 19 · P1 vs P7 · 2× playback**

The simulation lasts 16.75 seconds. Ziggs launches an attack at 0.50 s, hits at 1.00 s and casts at 3.75 s. All 68 frames, including the opening board, come from the same verified match.

## Replay this fight

Use a recent stable Rust toolchain. From the repository root, run the following once per output file.

```sh
cargo build --release --locked --workspace
cargo run --quiet --release --locked -p s19sim -- season-compact 19 baseline examples/season-per-seat-v1.json > match.jsonl
cargo run --quiet --release --locked -p s19sim -- replay match.jsonl
cargo run --quiet --release --locked -p s19view -- match.jsonl --round 4-1 --seat 1 --out replay.html
```

The [example options](examples/season-per-seat-v1.json) reproduce the original GIF. Omit the options file for a new **Season v2** match. Players now receive the same base orb counts and tiers at each modeled PvE payout, then open their orbs individually. Existing recordings select their original rules automatically.

Open `replay.html` in a browser. Click a unit to follow its target and mana. Use the arrow keys to step by 250 ms, **Next cast** to jump to a spell, or click a hit to inspect mitigation, shields and HP loss. **Full match** returns to the shop, bench, actions, draft and round results. English is the default. The **中文** button switches languages in place.

The viewer embeds 94 supplied portraits in one offline HTML file. You can [add item, augment and trait icons](docs/usage.md#local-portraits) from a local pack. Ordinary simulations never open artwork, a browser or a replay file.

## Run headless

```sh
cargo build --release --locked
cargo run --release --locked -- season 19 baseline
cargo run --release --locked -- sample calibrated examples/resistance.json
cargo run --release --locked -- verify-damage examples/resistance.json 128
cargo test --release --locked --workspace
```

- `season` runs the 19.1C season experiment with the calibrated combat model, economy, shop, draft, inventory, unlocks and augments.
- `run` reproduces the client-v4 comparison profile. The [frozen episode checks](tests/legacy.rs) cover 17 full traces across three policies.
- `sample` tests numerical opening boards. `forecast` and `assess` keep predictions separate from observed outcomes.

The **19.1C** hotfix is inferred from the pinned release family. The model is experimental. The [validation report](docs/status-19.1c.md) separates implementation coverage from measured accuracy and open questions.

[Contributing](CONTRIBUTING.md) · [Report a combat mismatch](https://github.com/HayatoKanee/tft-s19-sim/issues/new?template=combat_mismatch.md) · [Document a rule](https://github.com/HayatoKanee/tft-s19-sim/issues/new?template=rule_evidence.md)

[Apache-2.0](LICENSE) covers original code. See [artwork credits](viewer/NOTICE.md) for third-party material. This independent project is unaffiliated with Riot Games.
