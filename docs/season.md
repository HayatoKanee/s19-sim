# Recorded opening effects

> **Historical study.** These measurements and command examples refer to the [earlier implementation](https://github.com/HayatoKanee/tft-s19-sim/tree/91968508268f31e6c3874d7337df82d14a74c3c1). See the [Rust guide](rust.md) and [current validation report](status-19.1c.md) for this checkout.

This offline experiment uses the [19.1C public reference](https://www.littlebuddybot.com/en/set/) for numeric item and augment effects. The [patch notes](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/) help distinguish hotfixes. The contact order, additive stacking and rounding below are modeling assumptions. No game data downloads are needed to run the example.

Save this synthetic input to `local/example.json` and run `python -m s19sim odds local/example.json --seeds 100 --out local/example.html`. A single board, an array of boards and the registered openings format are supported. Use a fresh output path.

```json
{
  "patch": "19.1C",
  "round": "4-1",
  "left": [[21, 2, 3], [13, 2, 24]],
  "right": [[19, 2, 3], [7, 2, 21]],
  "gear": [{"side": "left", "cell": 24, "item": "archangel"}],
  "left_augments": ["boxing_lessons"],
  "scenarios": [
    {"name": "Delayed damage", "changes": {"right_augments": ["ascension"]}},
    {"name": "Alternate unit", "changes": {"right": [[19, 2, 3], [31, 2, 21]]}}
  ]
}
```

## What the odds mean

Omit a side's augments if they are unknown. The report prints `null` for that side and assumes zero bonus. An empty list means the analyst verified an empty selection. Supply up to three distinct tags. They travel with the opening through `odds`, client `probe`, `calibrate` and the blind `freeze` workflow. Future selections and outcomes belong in a separate file.

Optional `scenarios` apply to `odds` only. Each named case replaces whole fields in the starting board, using the same seed range. Change a side's lineup, gear, augments or instrument locations. The interval across cases includes the starting estimate and responds to the explicit alternatives only. A changed majority means at least one case gives a different majority class or no majority. Probabilities are never averaged across these assumptions. The Wilson interval still measures only sampling noise at the original input.

## Supported effects

Use [the season trial](season-trial.md) to carry a subset of these effects into a complete match. The standard `client` policy pool stays unchanged.

| Tags | Interpretation in the model |
| --- | --- |
| `boxing_lessons`, `group_hug`, `group_hug_ii` | Fixed local front row and adjacent allies are counted once at deployment, independently on both sides. |
| `glass_cannon`, `glass_cannon_ii` | Back row starts at reduced current HP after total HP is computed. Maximum HP is preserved. |
| `rare_collection` | Each distinct gated key on the field counts once. |
| `tons_of_stats`, `tons_of_stats_ii` | Flat team stats and base-speed-relative attack speed. |
| `plot_armor` | Resistances increase once on a nonlethal hit below half HP. |
| `ascension`, `partial_ascension`, `focused_fire` | Time bonuses apply before actions at their whole-second boundary. |
| `espresso`, `cry_me_a_river` | Combat effect only. Record components actually equipped in `gear`. |
| `armor`, `focus`, `vigor`, `haste`, `savings`, `study`, `grant` | Original research upgrades. The last three have no isolated combat effect. |

See the [item ID mappings](https://github.com/HayatoKanee/tft-s19-sim/blob/91968508268f31e6c3874d7337df82d14a74c3c1/s19sim/validation/opening_check.py) and [numeric deltas](https://github.com/HayatoKanee/tft-s19-sim/blob/91968508268f31e6c3874d7337df82d14a74c3c1/s19sim/gear.py). An ID mapping means that an effect is modeled. Recognition accuracy and combat fidelity require separate checks.

- Use `thief` with both visible rolls already equipped at second zero. An unidentified roll stays an explicit limitation. The reader rejects an incomplete set of rolls.
- The first packet applies `last_whisper` or `void_staff` before mitigation. A shorter application does not shorten the remaining shred. Burn ticks do not refresh either effect.
- `quicksilver` prevents modeled stuns and slows through the first 18 seconds. `archangel` starts a five-second clock at equip time. `crownguard` uses an independent eight-second shield. Stoneplate copies stack, using the current attacker count.
- `hand` samples its attack bonus at the next action step. `gunblade` selects a living ally with the lowest health fraction, including the holder. Healing order and special ability interactions still need independent clips.

- `sterak` and `radiant_sterak` have separate four- and six-second linear shield decay clocks. The model preserves unrelated shields. `bloodthirster` gives a one-time shield and extra sustain. `edge_of_night` and its radiant variant drop focus for an assumed second on a nonlethal hit and cleanse modeled debuffs.
- `bramble` responds to direct attacks after a one-tick delay. `ionic_spark` and `evenshroud` check the two-hex radius when an effect lands. Multiple resistance reductions of the same type do not multiply. `sunfire` prefers a nearby unburned target. `deathcap` and `deathblade` multiply bonus stats with integer rounding.
- `radiant_hand` and `radiant_stoneplate` have distinct stats and effects. Use `ionic_emblem` for a bearer gaining Ionic membership in `season`. The default model uses only the emblem's stat bonuses. Abstract components in self-play still follow the original simplified recipe table.

An opening with unrecognized equipment, effects or identities is a sensitivity study. Keep it out of the fully reviewed subset. See the [stage audit](stages.md).
