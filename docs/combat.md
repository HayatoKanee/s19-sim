# Headless combat experiments

> **Historical study.** These measurements and command examples refer to the [earlier implementation](https://github.com/HayatoKanee/tft-s19-sim/tree/91968508268f31e6c3874d7337df82d14a74c3c1). See the [Rust guide](rust.md) and [current validation report](status-19.1c.md) for this checkout.

The optional [v3 rules experiment](rules.md) checks starting-state measurements and isolates movement, critical hits and simultaneous effects. Existing profile IDs retain their behavior. The v2 study remains the reference for its historical replays.

Use `roles-v2` for the normal economy and `roles-cheaper-v2` for the reduced XP schedule. Both start at 1-1 with eight seats and use the full-match actions. The earlier `roles` and `roles-cheaper` profiles remain available for historical comparisons and replays. These experimental profiles are deterministic for a fixed seed and set of inputs.

## Complete matches

```sh
python -m s19sim run --profile roles --games 10 --seed 19 --check
python -m s19sim run --profile roles-v2 --seed 19 --compact --trace new.jsonl --check
python -m s19sim run --profile roles-cheaper --seed 19 --compact --trace numeric.jsonl --check
python -m s19sim replay numeric.jsonl
```

A run without a trace skips all per-tick snapshots. A compact trace adds `"frames": false` to its header and retains observations, actions, fight summaries, settlements and placements. The frame array in each summary is empty. Replay recomputes the same numerical transitions and checks every recorded row. Use `compare` with a [recorded reference](fidelity.md#video-comparison) to compare HP changes. A visual export requires a regular trace.

In Python, use `Game(seed=19, profile=ROLES, capture_frames=False)` or `play(..., profile=ROLES, trace=stream, compact=True)`. The direct `s19sim.duel.duel` function skips frames by default. Its optional `events=[]` argument accepts a fresh list per fight to record sparse casts, recovery and elimination times. Unit indices are in initial left-then-right deployment order. The target of an offensive cast is the intended primary target at cast time.

## Isolated fights

The CLI defaults to `client` and checks the patch on each input board before scoring. Use measurements from a confirmed 19.1C recording. Keep archival observations with their original patch.

Save this synthetic array as `boards.json`. The model needs only the round and the starting pieces.

```json
[
  {
    "id": "example",
    "patch": "19.1C",
    "round": "2-1",
    "left": [[29, 1, 8], [10, 1, 16], [14, 1, 21]],
    "right": [[9, 2, 3], [7, 1, 21]],
    "left_instruments": [15],
    "gear": [
      {"side": "right", "cell": 21, "item": "shojin"},
      {"side": "left", "cell": 21, "item": "bow", "second": 1.25},
      {"side": "left", "cell": 21, "item": "upgrade_bow", "second": 2}
    ]
  }
]
```

```sh
python -m s19sim probe boards.json --lineups --seeds 100
python -m s19sim probe boards.json --lineups --model roles --seeds 100
python -m s19sim probe boards.json --lineups --model roles --opening-only --seeds 100
python -m s19sim probe boards.json --lineups --model roles --equipment --timings --seeds 100
python -m s19sim probe boards.json --lineups --model roles --equipment --sensitivity --seeds 100
python -m s19sim probe boards.json --lineups --model roles-v2 --opening-only --timings --outcomes --seeds 100
```

- A piece is `[catalog key, stars, cell]`. Each side uses cells 0–27 from its own perspective, seven per row, starting at the front. The opposing half is rotated 180 degrees. Use a unique `id` when supplying multiple examples of the same round.
- Without `--lineups` the input is a full recording reference with optional opening boards. The control is the original formation model. `--model roles` changes the resolver. `--equipment` additionally enables measured gear, stacking speed and instrument positions. Board inputs are validated even when their effects are disabled.
- `left_speed` and `right_speed` list initial cells with a stacking attack-speed item. `left_instruments` and `right_instruments` list empty initial cells. Instrument effects require at least three distinct members, or five for two instruments. Adjacency is evaluated once at deployment. Instrument positions do not block movement.
- Gear follows the initial occupant of a cell. The optional `second` is relative to combat start, in quarter seconds from 0 up to 59.75. An event at zero takes effect before the first step. Later events apply before that step's attacks, only to a living holder. Events are ordered by time, preserving input order on ties. A holder has three slots. The repeatable tags are `stoneplate`, `vow` and `promised_vow`. Use one variant consistently on each holder. `upgrade_bow` replaces `bow` with `kraken`, `upgrade_vest` replaces `vest` with `vow` and `upgrade_belt` replaces `belt` with `visage`. An upgrade requires its component on the same holder and adds only the difference. Supply `"gold": 19` for a `gambler` entry if the observed balance is 19. The balance is frozen at equip time. See [the numerical item table](https://github.com/HayatoKanee/tft-s19-sim/blob/91968508268f31e6c3874d7337df82d14a74c3c1/s19sim/gear.py) for supported tags.
- A timed gear experiment conditions on an action taken during combat. For a strictly pre-combat forecast, use `--opening-only` in place of `--equipment`. This includes speed and instruments and discards gear with a positive timestamp. Autonomous full games only use the ordinary simulated item system. They never read these measurement files.
- When an outcome is available, add an optional `"observed": {"loss": 0, "signed": 4, "dealt": [320, 290, 930]}` to a board. Here the example values are synthetic. Labels enter only the scoring step. Omit unknown values. In particular, a winner's loss of zero gives no information about the opponent's HP loss.

### Recorded choices in the 19.1C study

[Opening effects](season.md) explains observed augment tags, additional equipment and uncertainty across alternative lineups.

Use `--opening-only` for an independent deployment forecast. For example, this single holder uses all three slots.

```json
[
  {"side": "left", "cell": 2, "item": "belt"},
  {"side": "left", "cell": 2, "item": "promised_vow"},
  {"side": "left", "cell": 2, "item": "promised_vow"}
]
```

- `promised_vow` combines [Protector's Vow](https://lum.gg/tft/items/set19/protectors-vow) with the [Promised Protection](https://tft.ninja/sets/19/augments/promised-protection) selection. The deployment estimate adds 175 HP and 20% mana gain per copy. All starting modifiers apply before the opening grants. Two enhanced copies on a 30/90 unit give 86/90, consistent with the [opening mana bar](https://www.youtube.com/watch?v=XKVncSFquRs&t=94s). Each available shield triggers once. Stacking and rounding remain hypotheses.
- The [belt](https://op.gg/tft/meta-trends/item/DA_Component_GiantsBelt) contributes 150 HP. The [completed item](https://lum.gg/tft/items/set19/spirit-visage) contributes 300 HP in total. Its first missing-health recovery is modeled one second after equip. `flickerblades` uses the [published attack stacks](https://lum.gg/tft/items/set19/flickerblades) per basic attack, independent of extra damage packets. Avoid also setting `left_speed` or `right_speed` for the same effect.
- `left_health_db` and `right_health_db` select the [recorded health preset](https://www.youtube.com/watch?v=XKVncSFquRs&t=213s). Only 10 dB with exactly two different members is measured. Use 0 or omit the field if inactive. The model adds 16 percentage points to members and 8 to allies under the [shared bonus](https://tft.ninja/traits/illbeats). An edit marked for next round is insufficient to identify the current mix.
- `left_heart_bias` and `right_heart_bias` take the selected catalog key. Only key 9 with one holder and three or more distinct members is covered. The [periodic recovery option](https://tft.tools/info/units/da_sett19) uses a linear missing-health estimate. Omit the field when the choice is unknown. A selection inferred from later healing belongs only in a separate diagnostic.

### Reading the measurements

Every case runs seeds 0 through N−1. A positive signed result is damage to the right player. A negative result is damage to the left. Zero is a draw, which costs both players the stage base damage. `loss_counts` measures only the left player's loss. `signed_counts` keeps both directions. `direction_rate` is the fraction of labelled draws, wins and losses with matching direction. `signed_exact_rate` requires the same signed amount. `signed_mae` averages absolute signed errors over seeds and cases. Each formation counts as one observation, however many seeds it uses.

`dealt_mean` is the mean HP removed by each left unit, in input order. `dealt_mae` compares these means to the recorded scoreboard. Shield absorption, self decay and overkill have different accounting from actual HP removed. Report this separately from player HP loss.

`--timings` groups numerical events by side, initial cell, kind and occurrence. Medians are conditional on that occurrence. Check `seen` before interpreting a late cast or an elimination. `--sensitivity` moves one unit to each available adjacent cell and repeats the same seeds. It keeps equipment attached and instruments stationary. These variations are diagnostic. They are excluded from the primary score.

## Checking final health

For a worked example save this array as `boards.json`. This is a synthetic scoring example. Each label is optional.

```json
[
  {
    "id": "example", "round": "2-1", "patch": "19.1C",
    "left": [[7, 1, 21], [7, 1, 22]],
    "right": [[9, 1, 3]],
    "observed": {
      "signed": 4, "loss": 0,
      "survivors": {"left": [21, 22], "right": []},
      "vitals": [
        {"side": "left", "cell": 21, "hp": 53},
        {"side": "left", "cell": 22, "percent": [40, 60]}
      ],
      "seconds": [14, 17]
    }
  }
]
```

Use `--outcomes` to collect health summaries without saving frames. The resolver receives deployments, gear and simulation options. Labels are read after each simulation batch. A unit's identity is its side and starting cell, even if two units share a key. Include all survivors on both sides when specifying `survivors`. Omit any unreadable HP measurement. Health percentages use the simulated final maximum after buffs, with inclusive bounds. Dead units cannot pass a health check.

| Output | Interpretation |
| --- | --- |
| `direction_rate`, `signed_exact_rate` | Fraction of sampled fights agreeing on the three-way result or exact signed player damage. Positive damage favors the left side. |
| `survivor_sets` | Per-case histogram of surviving starting cells on both sides, available without observations. Sorted by seed count, then cells. Equal counts remain tied. |
| `survivor_set_rate` | All surviving identities agree, including the absence of extra survivors. |
| `joint_rate` | Same survivors and every available HP reading within bounds on the same seed. This can include partial measurements. |
| `all_hp_rate` | Exact final HP for both rosters. Only boards with numeric HP for every survivor and known survivor identities qualify. |
| `joint_timed_rate` | All survivor identities and measured HP agree and time lies in the observed window. Every survivor must have a reading. Intervals are permitted. |
| `direction_brier`, `signed_crps` | Mean squared probability error summed over loss, draw and win, and the continuous ranked probability score of signed damage. Lower is better. |

Check the corresponding board counts. Missing measurements give a null rate. `signed_supported` only counts how many observed margins occurred at least once. Sampling 100 seeds for one board gives one observed fight and 100 simulated alternatives.

## Revised resolver

The [v2 resolver](https://github.com/HayatoKanee/tft-s19-sim/blob/91968508268f31e6c3874d7337df82d14a74c3c1/s19sim/refined.py) assigns random draws and simultaneous actions by initial local cell while retaining caller order in the trace. Melee ties use center distance after hex distance and role. Path choice, packet travel and the 250 ms time step are numerical approximations.

- Mana overflow is capped at one cast using the [mana reference](https://wiki.leagueoflegends.com/en-us/TFT%3AMana). [Quarter-second clock estimates](https://github.com/HayatoKanee/tft-s19-sim/blob/91968508268f31e6c3874d7337df82d14a74c3c1/s19sim/timing.py) use the [TFTraits timings](https://www.tftraits.com/cast-timelines) where available. Separate locks allow attacks while some buffs still suppress mana. The measured six-attack window comes from the [recorded fight](https://www.youtube.com/watch?v=DL-G1oYvEd8&t=13094s).
- [Additional estimates](https://github.com/HayatoKanee/tft-s19-sim/blob/91968508268f31e6c3874d7337df82d14a74c3c1/s19sim/estimates.py) cover the 63 keys that use a role average in v1. `projection_keys` lists these estimates on the input board. Coverage means that a numerical rule exists. Actual targeting, transformations, summons, scaling and equipment interactions still require measurements.
- [Team modifiers](https://github.com/HayatoKanee/tft-s19-sim/blob/91968508268f31e6c3874d7337df82d14a74c3c1/s19sim/bonuses.py) use unique roster membership for effects including [Heartsteel](https://tft.ninja/sets/19/units/sett), [Slayer](https://tft.ninja/sets/19/units/katarina), [Bodyguard](https://tft.ninja/sets/19/units/kennen) and [Hyperpop](https://tft.ninja/sets/19/units/ziggs). Explicit in-fight equipment events are supported only by the board probe. Full games use the simulator's abstract inventory.
- The clock enters overtime after 30 seconds and stops at 45 seconds. The [historical overtime changes](https://teamfighttactics.leagueoflegends.com/en-au/news/game-updates/teamfight-tactics-patch-13-22-notes/) inform the scaling assumptions. Neither those notes nor a matching replay establish the live server's timing.

## Original resolver and common sources

- [Base stat provenance](fidelity.md#tactical-v2) and [role priors](https://www.tftclimb.com/en/cheatsheet/tft-roles-mana) inform the initial state. The model uses [role-specific mana gain](https://wiki.leagueoflegends.com/en-us/TFT%3AMana), a one-second lock and a separate attack clock. Roles cover 94 keys. [Numerical effect definitions](https://github.com/HayatoKanee/tft-s19-sim/blob/91968508268f31e6c3874d7337df82d14a74c3c1/s19sim/parameters.py) cover 31 keys through reduced effects or custom rules. The remaining keys use role averages and appear in `role_fallback_keys`. An empty fallback list says nothing about how faithful the effects are.
- The fixed step is 250 ms. A living target in range stays selected. Otherwise distance, role priority and a seeded tie break determine the next candidate. Occupied cells block movement. Competing moves resolve before queued hits. Some effects use a line through hex centers, others approximate multi-hit abilities with a single packet or pulses. The 40-second overtime threshold, 60-second limit, hit ordering, geometry, delays and rounding are modelling choices.
- Examples include [Gnar's attack counter](https://tft.ninja/sets/19/units/gnar), [Renekton's health gain](https://tft.ninja/sets/19/units/renekton), [Zoe's interception](https://tft.ninja/sets/19/units/zoe), [Ekko's delayed recovery](https://tft.ninja/sets/19/units/ekko) and [Swain's periodic effect](https://tft.ninja/sets/19/units/swain). Group bonuses are partial. [Instrument effects](https://mobalytics.gg/tft/guides/set-19-beach-pop), [Frontman](https://tft.ninja/sets/19/units/sett) and [Encore](https://tft.ninja/sets/19/units/neeko) are approximated.
- Item priors include [Shojin](https://lum.gg/tft/items/set19/spear-of-shojin), [Vow](https://lum.gg/tft/items/set19/protectors-vow), [Stoneplate](https://lum.gg/tft/items/set19/gargoyle-stoneplate), [Bodyguard](https://lum.gg/tft/items/set19/bodyguard-emblem) and [Heartsteel](https://lum.gg/tft/items/set19/heartsteel-emblem). The provided 19.1B recording shows [Flail](https://www.youtube.com/watch?v=DL-G1oYvEd8&t=5908s), [Frontman](https://www.youtube.com/watch?v=DL-G1oYvEd8&t=8552s), [Gambler's Blade](https://www.youtube.com/watch?v=DL-G1oYvEd8&t=13016s) and [Kraken's Fury](https://www.youtube.com/watch?v=DL-G1oYvEd8&t=15078s). Live reference values can change between patches.
- Hidden RNG, uncertain starting cells, unidentified items, incomplete traits, summons and unobserved choices all limit accuracy. A reproducible match verifies the implementation. Real-match agreement must be measured on separate observations.
