# tft-s19-sim

Run an eight-player Teamfight Tactics Set 19 match offline. Replay any decision, follow a unit through combat, or test a policy against seven opponents.

[中文说明](docs/zh.md) · [Usage guide](docs/usage.md) · [Validation results](docs/stages.md) · [Contributing](CONTRIBUTING.md)

<p align="center">
  <img src="docs/replay.gif" width="640" alt="Round 4-1 at 4× speed. P1 starts with six units against seven, wins with five survivors and deals 12 player damage to P7.">
</p>

**Seed 19 · Round 4-1 · 4× speed.** The board and damage table use the same emblems. You can also [load local portraits](docs/usage.md#local-portraits).

## Replay this fight

From the repository root, run these commands with Python 3.11 or newer. No packages or game client are required.

```sh
python -m s19sim run --seed 19 --check --trace match.jsonl
python -m s19sim view match.jsonl --round 4-1 --out replay.html
```

Open `replay.html` in a browser. Choose **Play** for the fight, **Planning** to see how the board took shape, or **Play match** to follow the rest of the game.

The default profile targets [19.1C](docs/rules.md#client-baseline). The hotfix is inferred. Combat and unlock rules are [partly modeled](docs/fidelity.md), so simulated odds can differ from live results.

[Estimate fight odds](docs/usage.md#headless-combat) · [Try the season rules](docs/season-trial.md) · [Write a policy](docs/usage.md#plug-in-a-policy)

## Contribute

[Report a combat mismatch](https://github.com/HayatoKanee/tft-s19-sim/issues/new?template=combat_mismatch.md) or [document a rule](https://github.com/HayatoKanee/tft-s19-sim/issues/new?template=rule_evidence.md). An anonymized stage 3–5 opening with the outcome recorded separately is especially useful.

[Apache-2.0](LICENSE) for original code. This independent project is not sponsored or endorsed by Riot Games. It includes no game artwork, client files or model weights.
