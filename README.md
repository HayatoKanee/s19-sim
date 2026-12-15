# tft-s19-sim

An offline, eight-seat simulator for Teamfight Tactics (TFT) Set 19 research. Test a policy against seven opponents, inspect its legal choices, and reproduce a surprising result one decision at a time. Python 3.11+ with no runtime dependencies.

**Contributions welcome.** A small, anonymized [combat mismatch](https://github.com/HayatoKanee/tft-s19-sim/issues/new?template=combat_mismatch.md) or [rule correction](https://github.com/HayatoKanee/tft-s19-sim/issues/new?template=rule_evidence.md) helps even without a code change. We especially need independently reviewed stage 3–5 openings, measurements for the six experimental [unlock signals](docs/season-trial.md) and isolated item, trait or augment tests. See [how to contribute](CONTRIBUTING.md).

The CLI targets **19.1C** with `client` by default. A match starts at 1-1 with eight players. Run `python -m s19sim audit-client "<install root>"` to compare the installed TFT release with `Shipping.rls-19.1.0.6110175`. The [balance patch is inferred](docs/rules.md#client-baseline). Offline runs stay pinned even after the installation changes. Read the [fidelity notes](docs/fidelity.md) before training.

For the same target in Python, pass `profile=CLIENT` to `Game` or `play` and `model="client"` to `probe`, `calibrate` and `audit_rules`. Low-level APIs retain their historical defaults for compatibility. Archived traces keep their original profiles.

| CLI profile | Action IDs | Replay |
| --- | --- | --- |
| `client` (CLI default) | 0–507 | 19.1C v4 with the revised shared pool, first guard tier and opening measurements. |
| `season` | 0–508 | [19.1C season trial](docs/season-trial.md) with six extra event paths, a shared Collab group and 12 combat upgrades in the draft pool. |
| `client-v3` | 0–507 | Archived 19.1C v3 transitions for existing match logs. |
| `economy` | 0–136 | Compact lineup and a score-based contest. Compatible with v0.2 logs. |
| `tactical` | 0–496 | Adds positions, movement, item combinations and tick-by-tick combat on a hex grid. |
| `tactical-v2` | 0–496 | [19.1 base stats](docs/fidelity.md#tactical-v2), mana, shields, target tracking and a jump to the next cast. |
| `full-match` | 0–507 | [Opening draft through final standings](docs/fidelity.md#full-match), neutral encounters, three upgrade choices and a per-round ledger. |
| `cheaper-levels` | 0–507 | Same full-match rules with the reduced XP thresholds observed in a 19.1B recording. |
| `roles` and `roles-cheaper` | 0–507 | [Experimental numerical combat](docs/combat.md) with role mana, targeted effects, recovery, and timed damage. The second profile uses cheaper levels. |
| `roles-v2` and `roles-cheaper-v2` | 0–507 | [Revised numerical combat](docs/combat.md#revised-resolver) with separate cast clocks, positional tie breaks, timed hits and unit-specific estimates. Both profiles are experimental. |
| `roles-v3` and `roles-cheaper-v3` | 0–507 | [Combat rule experiments](docs/rules.md) with independent random streams, simultaneous damage and healing, and measured attack and cast timing. Opt in to compare with v2. |

Run `python -m s19sim audit-rules --check` for offline rule tests. The [verification guide](docs/rules.md) separates historical patch notes, video measurements and modeling assumptions. Use opening measurements to catch impossible starting mana, attack ranges or maximum HP before interpreting the outcome.

## Inspect the season experiment

```sh
python -m s19sim run --profile season --seed 19 --check --trace trial.jsonl --unlock-stats
python -m s19sim view trial.jsonl --round 4-1 --odds-seeds 100 --out trial.html
```

Expand the season section below the board to inspect progress **before** each decision. In 100 eight-seat baseline matches, 22 of the 32 gated keys unlocked at least once. Six extra modeled paths are available in this profile. Their frequency depends on the policy and [experimental assumptions](docs/season-trial.md). The [paired recording check](docs/stages.md#client-and-season-on-the-same-inputs) still found two incorrect winners out of seven provisional openings.

## Headless combat

For a matchup, save [a tagged opening](docs/combat.md#isolated-fights) as `boards.json`. These commands resample the same deployment, including gear already equipped. Choose your side explicitly if it is on the right.

```sh
python -m s19sim odds boards.json --seeds 1000 --side left
python -m s19sim odds boards.json --model season --seeds 1000 --out season-odds.html
python -m s19sim odds boards.json --seeds 1000 --side right --out odds.html
```

For known team bonuses and uncertain inputs, [record augments or compare alternative openings](docs/season.md). The [stage 3–5 audit](docs/stages.md) documents the current failure cases and an independent player damage check.

The output separates wins, draws, losses and expected HP cost. The 95% Wilson interval describes sampling uncertainty inside this model. It excludes input mistakes and model error. [Model assumptions and missing signals](docs/fidelity.md#which-unlocks-can-fire) matter even after thousands of repetitions.

Before pairing, call `scout_odds(game.observe(seat), seeds=100)` during a `client` or `season` PvP planning step. Import it from `s19sim`. Pass `opponent=3` to examine a single live rival. Otherwise the report includes every live rival and a uniform average. This query starts independent RNGs and uses your perks, public deployments and their held components. It cannot read hidden rival perks or future decisions.

Use [meter calibration](docs/calibration.md) to compare fixed openings with recorded HP and mana, locate the first sustained discrepancy and inspect individual hits. Only the optional local clip reader needs the `vision` extra.

For new recordings, follow the [blind validation workflow](docs/validation.md) to register sources, freeze predictions before reviewing outcomes and export timestamped windows.

Training runs skip combat snapshots automatically. To retain a verifiable match with decisions, final unit health, damage and placement, use a compact log.

```sh
python -m s19sim run --seed 19 --check --compact --trace numeric.jsonl
python -m s19sim replay numeric.jsonl
```

For each confirmed opening include `"patch": "19.1C"`. Run `python -m s19sim probe boards.json --lineups --opening-only --outcomes --timings --seeds 100`. The [input example and metrics](docs/combat.md#isolated-fights) cover health observations and the optional one-hex sensitivity test. Use [survivor and HP checks](docs/combat.md#checking-final-health) to distinguish a correct player damage prediction from a correct final board.

[中文说明](docs/zh.md) · [Rules and sources](docs/fidelity.md) · [Contributing](CONTRIBUTING.md)

## Reproduce a match

From a checkout, run these commands without installing anything. Use a new filename for each trace.

```sh
python -m s19sim run --seed 19 --check --trace match.jsonl
python -m s19sim replay match.jsonl
python -m s19sim run --games 100 --seed 19 --policy baseline --opponents random --check
python -m unittest discover -s tests
```

For a console command, install with `python -m pip install .` and use `s19sim run`. The CLI reports seat 0 separately. Averaging placement across every seat always gives 4.5. The included `baseline`, `random` and `hold` policies are sanity checks. In particular, random actions often dismantle a useful lineup.

## Inspect a replay

```sh
python -m s19sim view match.jsonl --out replay.html
```

Add `--odds-seeds 100` to resample every PvP fight when exporting a `client` or `season` replay. This can take longer than generating the match itself. Each seat sees its own win, draw and loss rates for the final pairing and deployment. A mirrored opponent never replaces the original player's own forecast.

Open the exported file directly in a browser. **Play match** advances through planning and combat at the selected speed. Playback follows the winner after your seat is eliminated. **Standings** jumps to any player's last fight. Select a unit to track its target or choose **Next cast** to skip to a spell. Select a seat and choose **Planning** to inspect decisions with the arrow keys. The board shows the state before the highlighted action.

With a [recording reference](docs/fidelity.md#video-comparison), run `python -m s19sim compare match.jsonl reference.json --details` or add `--reference reference.json` to the view command. The comparison uses the first simulated player by default. The recording never changes the simulation.

If the reference includes enemy survivor counts, **Compare rounds** separates
player damage calculated from those counts from the damage in the independent
run. With estimated opening boards, run
`python -m s19sim probe reference.json --seeds 100`. The
[lineup test](docs/fidelity.md#lineup-tests) also supports two optional combat
experiments. Neither is enabled in normal matches.

Select **Battle** in a tactical PvP round to see the final deployment. Play or scrub the fight and select a unit to inspect its HP, equipment and damage dealt. The fight, results and final placements are post-match information. The viewer shows only recorded data. Economy logs have no positions or battle frames.

For readable unit and group names, optionally pass `--data local/ddragon`. In that folder, create `zh_CN` and/or `en_US` subfolders with the matching [16.24.1 metadata](docs/fidelity.md#check-local-metadata). Each locale needs `tft-champion.json`, `tft-stage-round-data.json` and `tft-trait.json`. With both languages present the viewer offers a language switch. Without a catalog it uses numeric keys. Only the local HTML contains imported names. Keep generated reports private if the input trace or metadata cannot be shared.

## Plug in a policy

```python
from s19sim import CLIENT, END, Game
from s19sim.policies import baseline


def choose(obs, actions):
    # Example policy. The mask contains global action IDs, including end.
    for action in obs.legal:
        if actions[action].kind == "buy":
            return action
    return END


game = Game(seed=19, profile=CLIENT)
while not game.done:
    actions = {}
    for seat in game.ready:
        view = game.observe(seat)
        actions[seat] = choose(view, game.actions) if seat == 0 else baseline(view)
    fights = game.step(actions)
print(game.placements)  # indexed by seat, 1 wins
```

- Every ready seat submits one integer action ID per step. All IDs are checked before mutation. A seat that ends planning waits for the others. The environment advances when everyone has ended or reached 32 actions.
- Use `game.actions` to decode IDs from `obs.legal`. The tactical table preserves all 137 economy IDs. Board and bench indices refer to current lists. `swap` takes the bench index first. Use `group_counts(view.board)` for the 27 group counts.
- Economy units contain a numeric key and star level. Tactical pieces add a cell and item tuple. `TACTICAL_INDEX[Action("move", board_index, cell)]` moves or swaps pieces. `TACTICAL_INDEX[Action("equip", bag_index, board_index)]` consumes an item from `obs.bag`. See [coordinates and recipes](docs/fidelity.md#tactical-profile).
- Observations are immutable snapshots. Opponent tuples contain seat, HP, level and board. Shop contents, exact gold, bench, unequipped items, future pairings and the market ledger stay out of opponents' views. Pass only the observation to your agent.
- To replace the contest, pass `resolve=fn` to `Game`. The function accepts two board tuples, stage and a dedicated random stream. Return nonzero signed integer damage, positive if the left side wins. The bundled recorder supports the default contest.

## Data for offline learning

Use `s19sim.episodes.play(seed, policies, trace=file, check=True, profile=TACTICAL)` with eight callables. Omit `profile` for economy. The JSONL header stores the seed and profile. Each step holds a batch of pre-action observations, chosen IDs and the subsequent fights. Fight fields are left seat, right seat, ghost flag and signed damage. Tactical logs add a fifth field for [battle details](docs/fidelity.md#tactical-profile). The footer holds placements, decision count, planning rounds and forced stops.

Use **only the individual observation** as policy input. Other samples in the batch belong to other players. Outcomes and the seed can leak information. Split datasets by match. A trace is synthetic and contains no human play. Replay re-executes saved actions and checks each observation, fight and result. It checks consistency. It cannot establish who created a trace. Pin the code revision and Python version for repeatable experiments.

## License

Original code is available under [Apache-2.0](LICENSE). No external assets, client files, upstream training code or model weights are distributed. This is an independent research project. Riot Games does not sponsor or endorse it. Third-party names and external data remain with their respective owners.
