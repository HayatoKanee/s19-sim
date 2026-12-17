# Calibrating an opening from visible meters

> **Historical study.** These measurements and command examples refer to the [earlier implementation](https://github.com/HayatoKanee/tft-s19-sim/tree/91968508268f31e6c3874d7337df82d14a74c3c1). See the [Rust guide](rust.md) and [current validation report](status-19.1c.md) for this checkout.

Use `measure` to read local clips and `calibrate` to compare a set of **fixed deployments** to observed health and mana. The scorer runs offline with the standard library. Provide a separate recording for an independent test if all available footage has influenced your choices.

## Numerical input

The [client baseline](rules.md#client-baseline) requires a 19.1C tag on each independent board. A recording or manifest uses one top-level tag shared by its fights. Conflicting nested tags, unknown versions and missing tags stop the run before scoring. Keep unlabelled and historical data separate. Never assign the target patch to a clip based only on its upload date.

Save an array of [opening boards](combat.md#isolated-fights) as `local/cases.json`. This small example is artificial.

```json
[
  {
    "id": "example",
    "patch": "19.1C",
    "game": "recording-a-game-1",
    "split": "development",
    "round": "2-1",
    "left": [[34, 1, 21]],
    "right": [[0, 2, 3]],
    "gear": [{"side":"left","cell":21,"item":"horn"}],
    "observed": {
      "winner": "right",
      "loss": 3,
      "timeline": [
        {"ms":0,   "side":"left","cell":21,"mana":9,"hp":100,"confidence":94},
        {"ms":100, "side":"left","cell":21,"mana":9,"confidence":94},
        {"ms":200, "side":"left","cell":21,"mana":9,"confidence":94}
      ]
    }
  }
]
```

```sh
python -m s19sim calibrate local/cases.json --seeds 100 --details
```

* Each piece is `[catalog key, star count, starting cell]`. Side and starting cell identify a unit throughout a fight, even when two copies have the same key. Gear must be assigned to a deployed unit. Only tick-zero equipment affects the prediction. The result reports the number of excluded later effects.
* Assign a stable game ID to every round. The scorer rejects repeated fights, duplicate IDs and games in both `development` and `holdout`. Freeze the model, roster and equipment before seeing the holdout result. Any subsequent corrections to those fights count as diagnostics.
* All labels are optional. `winner` accepts `left`, `right` or `draw`. `loss` is HP lost by the left player. `signed` is positive for damage dealt by the left side and negative for damage received. Use `winner` alone when damage is unknown. A final HUD value of zero can hide overkill. Do not use that difference as an exact loss.
* `timeline` rows contain integer percentages 0–100, a nonnegative time in milliseconds since combat began, and a 0–100 confidence score. Supply either or both meters. Omit invisible fields. An absent unit is not assigned zero HP. The confidence thresholds are operational filters, not calibrated probabilities.
* Each case contributes one majority winner and one most frequent player loss. Ties without a strict majority and ambiguous loss modes count as misses. Check `positive_loss_correct` separately to avoid over-crediting wins. `loss_mae` averages absolute losses against every seed, then weights fights equally.

## Timing and impact accounting

A 100 ms observation clock cannot give a 250 ms model sub-tick precision. Each seed contributes the nearest eligible tick within 200 ms. The comparison uses **that tick's** HP maximum or mana capacity. There is no extrapolation past the eligible window. A covered point needs 80% of seeds. An unavailable mana bar, including a dead unit's, contributes no mana reading.

A persistent divergence requires three consecutive observations 100 ms apart on the same unit and meter. For each point, 80% of all seeds must lie on the same side of the observation at every eligible tick, with error above 5 percentage points for health or 8 for mana. Readings below confidence 80 are skipped. The first such run is reported at its start, with a separate confirmation time. The nearest action and target are simulated context. Neither identifies the cause on its own. Inspect coverage before interpreting a missing divergence.

With `--details`, `series` contains observed percentages and predicted medians. The separate `impacts` ledger shows **seed 0 only**. Each resolved packet has launch and impact times, source and actual target, trigger, damage type, raw packet, amplified damage, resistance and the remaining damage after mitigation. The remaining damage equals shield absorption plus HP lost plus overkill. A stun end is in model ticks. Attack-triggered effects can deal magic damage. A cast with no damaging hit has no entry. The ledger omits missed packets and does not measure healing or economic effects. Use `probe --timings` for the separate cast and elimination clock.

## Optional clip reader

```sh
python -m pip install -e ".[vision]"
python -m s19sim measure local/manifest.json --out local/measured.json
python -m s19sim calibrate local/measured.json --details
```

Use constant 10 Hz, 1920 × 1080 clips with a fixed camera. Include about two seconds before first movement. Supply your own local badge and, optionally, item references. Paths are relative to the manifest. No images ship with the package. Coordinates below illustrate the schema and must match your capture.

```json
{
  "patch": "19.1C",
  "badges": [
    {"clip":"one.mp4","frame":16,"x":536,"y":570},
    {"clip":"one.mp4","frame":16,"x":935,"y":281}
  ],
  "icons": [
    {"clip":"one.mp4","frame":16,"x":536,"y":570,"item":"horn","slot":0}
  ],
  "fights": [
    {"clip":"two.mp4","frame_zero":20,"id":"b","game":"game-b",
     "split":"holdout","round":"2-1","left":[[34,1,21]],"right":[[0,2,3]]}
  ]
}
```

Coordinates reference the first interior HP column and the dark top separator. Frame indices start at zero. Order the badge samples by star count, starting at one. Item slots are 0–2. The detector reads red and green strips, checks the badge and border, then binds stable opening bars to the supplied formation. It abstains on ambiguous assignments, long gaps, zoom changes and obscured fields. Review `tracking.opening`, `unmeasured` and `item_suggestions` before accepting observations. Similarity does not establish identity. Suggestions never modify the gear used by the predictor. Character IDs still require a supplied roster. Keep raw clips and private labels out of version control.

## First casts and first contacts

Add `--casts` to `calibrate` to score the first visible mana reset. Add independent hit labels only where the recording identifies a direct hit. For example, this synthetic fight demonstrates the schema.

```json
[
  {
    "id":"first", "game":"example", "round":"2-1", "split":"development",
    "left":[[14,2,21]], "right":[[19,1,3],[8,1,2]],
    "observed":{
      "cast_samples":[
        {"ms":0,"side":"left","cell":21,"mana":60,"confidence":93},
        {"ms":200,"side":"left","cell":21,"mana":96,"confidence":91},
        {"ms":300,"side":"left","cell":21,"mana":0,"confidence":91},
        {"ms":400,"side":"left","cell":21,"mana":0,"confidence":93}
      ],
      "first_hits":[
        {"side":"left","cell":21,"target_cell":3,"ms":1750,"display_damage":350,"hp_loss_pp":25.4}
      ]
    }
  }
]
```

```sh
python -m s19sim calibrate local/first.json --seeds 100 --casts
python -m s19sim calibrate local/first.json --seeds 100 --timing-study fixed
python -m s19sim calibrate local/first.json --seeds 100 --timing-study distance
```

* `cast_samples` uses the timeline schema and replaces only the reset detector's input. This permits a dense 60 fps mana trace alongside a 10 Hz `timeline`. Without it, the detector uses `timeline`. Record milliseconds from combat start, including for hits. A source and an opposing target are identified by their **opening cells**.
* A reset needs a recent reading of at least 90%, a drop from at least 80% to at most 10% within 200 ms and a second low reading within 125 ms. A late start, an earlier drop greater than 15 points or a tracking gap above 300 ms excludes the event from first-cast scoring. `observed_reset` is a proxy. Its timestamp is the midpoint of the transition.
* One optional `first_hits` entry per caster specifies the reviewed recipient of the first direct wave. The simulation ignores burns, attacks, later waves and later casts for this check. A projected target and a recipient can differ. A first-wave time includes **all** recipients and requires coverage from at least 80% of seeds. Check `review.joint_seeds` to count runs with the right recipient and both times within 250 ms of the recording. `both_clocks_and_target` counts events where those runs exceed half of all seeds.
* `display_damage` is a visible number to compare to mitigated damage. `hp_loss_pp` is an isolated strip change in percentage points of the target's maximum HP. Absorption and overkill can make these differ. Only one packet on the reviewed recipient in a strict majority of all seeds permits an amount comparison. Omit unreadable values. Use the reported label and comparison counts alongside each error.
* `tracking.cell_suggestions` reports possible opening mistakes before combat. It requires one unmatched piece and one extra same-side bar of matching stars, at least six supporting frames and a unique vacant cell. A character can be obscured or replaced by a summon. Confirm identity and placement manually before changing a **copy** of the board. Suggestions leave the forecast and measurement bindings intact.

### Experimental timing

Both study options enable cast scoring and are limited to calibration. They leave training, the replay defaults and equipment assignments alone. The fixed study tests impact delays of 0.50 s for key 7, 1.75 s for 14 and 1.00 s for 22. For key 31, a [reported 2.5 s channel](https://www.tftclimb.com/en/champions/seraphine) motivates a ten-tick lock and ten packets from tick two. Packet count and launch timing remain estimates. The distance study varies only key 14's delay, using `round(5 + distance / 3)` quarter-second ticks at simulated launch positions. The speed and 250 ms clock are hypotheses.

The client profile and both of its timing studies apply an 8% mana cap reduction at three or four total K/DA stars. Count the highest tier of each distinct natural member once. Emblems, higher tiers and server rounding remain unverified. Historical `--model roles-v3 --timing-study` experiments retain 10%. See [Riot's 19.1 patch notes](https://teamfighttactics.leagueoflegends.com/en-gb/news/game-updates/teamfight-tactics-patch-19-1/). Adding one more regeneration point for a pair of distinct Prodigies is an interpretation of [the trait description](https://tft.tools/info/units/da_neeko19), still under test. The explicit [`red_buff` item](https://op.gg/tft/meta-trends/item/DA_RedBuff?detailsTab=items&version=19.1b) adds 45% attack speed and 3% amplification, applying the existing shared burn and healing reduction for five seconds. Compare identical loadouts to measure the timing effect separately from input corrections.

## Explicit utility mode

The item tag `horn` is an opt-in measurement for catalog key 34, one star at deployment. The base table gives 20/80. [TFT Codex](https://tftcodex.com/champions/bard.html) lists a second 20/210 resource bar and [TFT Tools](https://beta.tft.tools/info/items) describes a utility cast that replaces the damaging ability. The experiment leaves the initial mana at 20, adds 130 capacity and estimates 2 extra mana per attack from one-star meter steps. The public descriptions support extra mana, but the exact amount is a fitted assumption. A utility cast consumes mana and deals no direct damage. Following its first overtime cast the model returns to the base mode. This isolated fight has no bench or XP ledger. Other star levels, the timing of item removal and the full unmodified ability remain unverified.

An untagged piece keeps the earlier behavior. No profile automatically equips the item. Compare the same seeds with and without the tag. A better meter fit can coexist with worse placement or damage predictions.

## Client mechanics studies

These optional headless studies use the same `19.1C` source checks as `client`. The install identifies the release family. The hotfix and exact server implementation remain unverified. The experiment name is recorded as `combat_study`. Training, full matches and old replays stay on their pinned profiles.

```sh
python -m s19sim probe local/openings.json --lineups --model client --opening-only --outcomes --timings --combat-study combined
python -m s19sim calibrate local/readings.json --model client --seeds 100 --combat-study carry
```

| Study | Comparison |
| --- | --- |
| `approach` | Shortest legal walk to firing range, a center-distance limit for reach four, adjacent interceptors, retention of a reachable target and three walking steps per second |
| `recovery` | Two-member additive regeneration, first [Bodyguard](https://tft.ninja/traits/bodyguard) breakpoint with the team bonus added to the member bonus, passive caster mana after actions, one emergency shield per downward crossing and rounding the total maximum once |
| `release` | Recovery with an opening windup, delayed impacts, one observed item counter increment per key 13 cast and a fresh caster attack cycle after casting |
| `impact` | Line geometry, a guaranteed primary for the split beam, reacquisition after death and one shared budget across six field pulses |
| `combined` | Approach, release and impact together |
| `carry` | Combined with the old attack clock continuing through a caster lock |
| `nearby` | Carry with a three-hex bound from the primary to the other beam recipient. One visible hit supports reaching three hexes. A possible miss at four could also arise from movement or an earlier elimination. |
| `compound` | Nearby with attack charge and damage scaled by 1.1 to the power of the overtime step. The [historical patch note](https://teamfighttactics.leagueoflegends.com/en-au/news/game-updates/teamfight-tactics-patch-13-22-notes/) and [independent rule summary](https://tftips.app/en/specs/battle) motivate testing both stacking conventions. Penalties and tick boundaries stay fixed. |
| `timeline` | Compound with a separate fractional damage remainder per recipient, tank attack mana after incoming hits, and carry only on the grant that fills the bar. Damage mana stops at capacity. The beam selects secondary recipients at contact without a distance limit. A lone recipient takes both shares in one packet. |
| `cadence` | Timeline with carry hidden until the mana lock ends, emergency item mana grouped with the triggering hit, and no on-damage mana from ambient pulses. Keys 3, 9, 13, 18, 20, 32 and 45 have experimental timing changes. A recorded belt upgrade tests removal before applying the completed item's full HP grant. |
| `projected` | Cadence with a separate emergency shield experiment. Check whether pre-hit HP minus the amplified damage before mitigation would cross 40%. Deduct actual damage first and require positive HP loss and a surviving holder. This can activate a shield earlier. |

The timing, retargeting, resource order and rounding are testable hypotheses. The third-party [targeting overview](https://tftips.app/en/specs/battle), [cast clocks](https://tftraits.com/cast-timelines) and public descriptions for [key 20](https://tft.tools/info/units/da_illaoi19), [key 25](https://tft.tools/info/units/da_lux19), [key 37](https://tft.tools/info/units/da_draven19) and [key 9](https://tft.tools/info/units/da_sett19) informed the tests. The [development recording](https://www.youtube.com/watch?v=XKVncSFquRs&t=155s) supplied timing and panel checks. These sources cannot certify the server's order of operations. No observed path or measured winner is passed to the encounter.

Use `--opening-only` to exclude later equipment changes. Compare the same initial information, seeds and common visible timestamps across studies. A view of an item or a trait choice after combat starts belongs in a separate sensitivity run. `calibrate` always excludes later gear and enables first-cast scoring for these studies. Choose only one of `--timing-study` and `--combat-study`.

The [historical overflow rule](https://teamfighttactics.leagueoflegends.com/en-sg/news/game-updates/teamfight-tactics-patch-14-15-notes/) motivates testing which gain can carry across a cast. The exact same-tick order and the grouping of emergency mana remain uncertain. The three experiments leave the pinned replay profiles unchanged.

For these studies, the `mitigated` field records the integer debit including accumulated fractional loss. It equals `absorbed + hp_lost + overkill`. The optional `display_damage` field gives the independently truncated number for a single hit when it differs from the debit. For a first contact, mark the first video frame with the number and a corresponding bar change. Record any uncertainty when several events overlap. A later frame with a legible number can overstate the travel time.

Use `joint_with_duration_hits` for same-run agreement across the exact survivor identities, all observed HP intervals and the duration window. Include the signed damage when labeling the board so its consistency with the survivor count is checked. Keep any tighter video-derived intervals separate from the original measurements. A hit inside a bar interval cannot establish exact integer HP. A thousand seeds on one board still represent one recorded fight.

For a separately identified [Big Solo](https://tft.ninja/augments/big-solo) icon, set `"right_big_solo": true` together with `"right_heart_bias": 9` in a diagnostic copy of the opening. The equivalent `left_` fields work on the other side. This tests a 2.5 multiplier on each active [Heartsteel](https://tft.ninja/traits/heartsteel) contribution for the selected holder. Each contribution is truncated before other modifiers. Only three or four distinct members and a single selected key 9 are covered. A visible icon does not establish a selection. A choice inferred from later healing must stay out of opening-only comparisons, even if a timestamp was never attached to that choice. Later equipment changes go in the `gear` array with a positive `second`.

### Final readings with shields

A gray shield segment can make a panel number larger than unshielded HP. Supply the full bar width and the two segment lengths in pixels. The following measurement comes from [396.5 s](https://www.youtube.com/watch?v=XKVncSFquRs&t=396s).

```json
{"side":"left","cell":3,"panel":{"current":1833,"maximum":2503,"width":240,"green":122,"gray":31,"uncertainty":2}}
```

Use this as a single entry in `observed.vitals`. Choose one of `hp`, `percent` and `panel` per survivor. Under the shared-scale hypothesis, `maximum / (width - gray)` converts each pixel to health points. The estimator checks the green estimate against the printed total minus the estimated shield. Default tolerance is two pixels per segment and one point of display rounding. Inconsistent panels are rejected. Use an ordinary HP measurement when a shield is absent and the number is unambiguous.

`inferred_hp_hits` counts membership in the inferred interval. A panel `vital_hits` match also requires the correct maximum, a positive shield, and exact agreement of HP plus shield with the printed total. `vital_miss` measures distance to the HP interval alone. A panel never qualifies for `exact_readings` or `all_hp_exact`. Percentage estimates from unit bars and numerical panel checks have different uncertainty.

## Check the roster before tuning

`tracking.counts` compares each declared formation with the last seven frames through frame zero, when a start banner may disappear. Two consecutive frames with excess near-full bars yield `excess`. A single excess frame yields `uncertain`, a peak below the declaration yields `incomplete`, and a matching peak yields `consistent`. Review the coordinates in `visible` at `peak_frame`. Summons can add bars and occlusion can hide them. Agreement on count provides no identity guarantee. A discrepancy never changes the lineup or automatically excludes a fight from the score.
