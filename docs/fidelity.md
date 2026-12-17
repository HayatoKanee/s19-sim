# What the model measures

> **Historical study.** These measurements and command examples refer to the [earlier implementation](https://github.com/HayatoKanee/tft-s19-sim/tree/91968508268f31e6c3874d7337df82d14a74c3c1). See the [Rust guide](rust.md) and [current validation report](status-19.1c.md) for this checkout.

The CLI uses the [19.1C client baseline](rules.md#client-baseline). The original `s19.1-economy-v1` profile isolates economic choices in an eight-seat market. Both tactical profiles share the economy and replace the fight model as described below. Always report the policy lineup, seed range, revision and contest model with results.

| Area | Evidence | Implementation and limits |
| --- | --- | --- |
| Unit indexing | [Static metadata documentation](https://developer.riotgames.com/docs/tft#data-dragon) | 94 keys sorted by cost, tier and stable ID. Four 7-gold entries use tier 5. Distinct IDs with equal display names stay distinct. |
| Round order | Standard19 schedule in the same distribution | 35 PvP rounds and 6 neutral planning rounds at most. Starts at 2-1 with three different one-cost units, 10 gold, 100 HP and level 3 with 2 XP. Skips the opening and carousel. Neutral rounds have no loot or fights. Augment dates are metadata only. |
| Shop and XP | [19.1 rules](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/) and [secondary odds table](https://www.tftclimb.com/cheatsheet/tft-shop-odds) | Five offers. Spend 2 to refresh or 4 for 4 XP. Level 7 to 8 requires 60 XP. Caps at level 10. Tier supply per key is 30, 25, 18, 10 or 9. Empty tiers have their weight redistributed. A lock skips one free refresh. |
| Ownership | [Shared pool and unlock rules](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/) | Offers reserve copies until released. All refreshing shops return stock before dealing in seeded order. Three copies merge recursively up to three stars in the earlier profiles. The current client supports a fourth star for one-cost keys. Full benches may buy an immediate merge. Sale refunds cost times copies, less one for upgraded units above one cost. |
| Unlocks | [Condition list](https://www.hexandroll.com/en/guides/tft-set-19-unlockable-champions/) and [group membership](https://tft.ninja/sets/19/units) | The original economy and archived profiles have 58 ordinary and 36 gated keys. The current [client](#which-unlocks-can-fire) uses 62 ordinary and 32 gated keys. |
| Income | Research assumptions | Each new planning round gives 5 gold, 2 XP, up to 5 interest and one bonus per streak threshold of 3, 5 and 6. PvP wins give 1 gold before interest. No special income sources. |
| Economy fights | Synthetic proxy in [combat.py](https://github.com/HayatoKanee/tft-s19-sim/blob/91968508268f31e6c3874d7337df82d14a74c3c1/s19sim/combat.py) | Score uses cost, stars, a small generic group bonus and seeded noise. There are no spell casts, pathfinding, targeting, actual trait effects, items, augments, encounter effects or hex positions. Stage and score gap determine damage. |
| Pairing and exit | Research assumptions | Random pairing each PvP round. One unmatched seat faces a copy of another board. Only the unmatched seat is affected. Simultaneous losses are ordered by final HP with seeded tie breaks. At 8-6 remaining seats are ranked by HP. |

## Tactical profile

These rules support controlled tests of movement and equipment. They are original assumptions. No held-out human outcomes have been used to calibrate them.

- **Position.** A `Piece` is `(key, stars, cell, items)`. The bench uses cell −1. A1 through G4 are cells 0 through 27 in row-major order, with row 1 facing the opponent. Deployment uses the first empty cell. Movement into an occupied cell swaps the occupants. The two battle halves use cells `28 + left_cell` and `27 - right_cell`. Odd zero-based rows shift right by half a cell.
- **Inventory.** A separate seeded random stream per seat grants two components at the start and one on each of 3-1 through 8-1. IDs 0–3 stand for Power, Guard, Vitality and Tempo. Two components on a piece combine in a single slot. IDs 4–13 enumerate the ten unordered pairs in [RECIPES](https://github.com/HayatoKanee/tft-s19-sim/blob/91968508268f31e6c3874d7337df82d14a74c3c1/s19sim/formation.py). Three slots can still accept a component that completes an existing pair. Items stay on benched units. Selling returns all items. A merge preserves the first deployed copy's cell, keeps completed pairs first and returns overflow to the inventory.
- **Fight.** [arena.py](https://github.com/HayatoKanee/tft-s19-sim/blob/91968508268f31e6c3874d7337df82d14a74c3c1/s19sim/arena.py) assigns one of three ranges by numeric group membership. Cost and stars set a base scale. Group counts provide a small generic bonus. Each tick, units choose the nearest enemy, breaking ties by HP then cell order. They attack within reach or try to step into a vacant neighboring cell closer to the target. Contested moves use a seeded draw. Both teams act before damage is applied. Overkill is excluded from damage totals. After elimination or 32 ticks, remaining HP decides the winner, with a seeded draw on ties. Player damage equals the stage baseline plus the winning survivor count, with a minimum bonus of one.
- **Recording.** Economy logs retain `s19sim/1`. Tactical logs use `s19sim/2` and add a private `bag` to each observation. Each fight appends `(ticks, left, right, frames)`. Team entries are `(starting_piece, remaining_hp, damage_dealt)` in deployment order. Frame 0 records both starting lineups. Each subsequent frame stores `(cell, hp, cumulative_damage)` per fighter, left team first. Zero-HP entries no longer occupy cells. Coordinates in the viewer rotate so the selected player's team starts at the bottom.

### Compare two formations

This small experiment keeps the opponent and seed list fixed. A change in win count checks that positioning affects this model. It provides no evidence of predictive accuracy in live matches.

```python
from random import Random
from s19sim import Piece
from s19sim.arena import battle


def lineup(front, back):
    return Piece(0, cell=front), Piece(13, cell=back)


opponent = lineup(3, 24)
for board in (lineup(3, 24), lineup(24, 3)):
    wins = sum(battle(board, opponent, 4, Random(seed))[0] > 0 for seed in range(200))
    print(wins)
```

## Tactical v2

`s19.1-tactical-v2` keeps the original planning actions. [Base stats](https://github.com/HayatoKanee/tft-s19-sim/blob/91968508268f31e6c3874d7337df82d14a74c3c1/s19sim/stats.py)
come from the [TFT AlphaSim 19.1 table](https://tftalphasim.com/en/database)
as observed on 2026-12-14. All 94 names and costs were matched to the local 19.1
catalog, including both Akali variants. The [Riot 19.1 patch notes](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/)
corroborate Lee Sin and Mordekaiser starting HP and Aphelios mana. Other fields
are community values. The snapshot stores HP and AD by star, attack speed in
hundredths, armor, magic resistance, range and initial / maximum mana.
Key 93 has zero base AD. Its special ability is unmodeled and the generic
AD-based spell can also deal zero damage.

The remaining mechanics are experimental. Each half-second tick locks a reachable
target, routes around occupied cells and resolves simultaneous actions. Every
actor gains 2 mana per tick and 10 per attack up to its cap. A zero cap disables
casting. Full mana triggers an original effect based on range, with a ward at
range 1, area pulse at 2 and bolt above 2. Wards apply before hits. Attacks
use armor and casts use magic resistance. The damage multiplier is 100 / (100 +
resistance). Item and group bonuses are synthetic. Damage rises by 5 percentage
points per tick after 40 seconds. A double knockout or a draw at 60 seconds
costs each real participant stage damage. A ghost never takes player damage.
These choices have yet to be calibrated against recorded fights.

Schema `s19sim/3` appends draw loss to the fight detail. Frame rows contain
cell, HP, cumulative HP damage dealt, mana, shield, target index, action,
cumulative damage absorbed and mana cap. Target indices use left then right
deployment order with -1 for none. Select a piece to follow it across ticks.
Open a v2 replay with `#plan` to start in planning mode.

## Full match

The `full-match` and `cheaper-levels` profiles use schema `s19sim/4`. Both start with
eight level-1 players and an empty market. The simulated match runs to
one survivor or the 8-6 horizon. Ties on closing HP use a seeded shuffle.
A full trace has a `settlement` on the final decision batch of every round.
It records remaining HP, damage taken, streak, level, XP, gold, income and rank.
Income covers changes from the end of actions through preparation of the next
round. A zero rank means that seat is still playing.

- During a shared draft (1-1 and later rounds ending in 4), the lowest HP picks
  first with shuffled ties. Only that player is ready. IDs 497–504 index the
  remaining offers in `obs.phase.offers`. The first pick grants a starter and a
  component. Later picks give a component plus 2 gold or 2 XP. A draft preserves
  a locked shop and pays no extra interest.
- There are three opening neutral encounters, then one per stage ending in 7.
  Neutral fights use opponent index -1 and do not change PvP streaks. Neutral
  formations use original practice opponents with scaled HP and AD. The first
  three grant 1 gold on a win with no loss penalty. Later wins grant 2 gold.
  Starting XP, payouts, compositions and the damage model remain assumptions.
- At 2-1, 3-2 and 4-2 the player chooses one of three private options via IDs
  505–507. Choices come from seven original perks. Bonuses are applied to
  temporary fighters or to the player's economy. Selected perks never repeat.
  For every phase, use `obs.legal` and `game.actions` to select a valid action.
- Level progression in the discounted profile uses the visible thresholds
  of 2, 4, 8, 18, 34, 58, 66 and 66 for levels 2 through 9. These were observed
  in one recording. The regular profile keeps the higher costs from level 3.
  Both use tactical v2 combat, including its generic spell and trait limitations.

The current full-match profiles carry a `-v2` suffix in JSONL. For PvP the
stage 1–8 base values are 0, 2, 6, 7, 10, 12, 17 and 150, following the
[Set 19 damage table](https://www.tftclimb.com/en/cheatsheet/tft-player-damage).
Add one per surviving enemy on a loss. Draws charge both real seats the base.
The late stages and draw rule need more video evidence. Practice encounters
keep their own schedule. `full-match-v1` and `cheaper-levels-v1` retain the
previous damage schedule for level-1-start traces. An earlier level-3 prototype
shared a header with v1 and is incompatible. Replay rejects inconsistent logs.

## Video comparison

The client profile requires `"patch": "19.1C"` on the recording. Use the original profile when reproducing historical scores. A 19.1B result cannot establish accuracy on 19.1C.

The optional reference is an independent sequence of visible checkpoints.
Supply a UTF-8 JSON object with `version` 1, a YouTube `video_id`, text fields
`patch` and `context`, integer `start` and `finish` in video seconds, final
`placement`, `terminal_second`, `terminal_hp` and a `rounds` list. Each row must
give a consecutive `round` label starting at 1-1, the increasing integer
`second` and visible pre-damage `hp`. Optional fields are `level`, `gold`,
and together `xp` and `need`. Leave obscured fields out. The result screen can
appear after the last damage. Keep the time of that damage separate.

The viewer plots the recorded HP with a dashed line. Its table always uses
simulated seat 0. The CLI allows `--seat` from 0 to 7. Each comparison pairs
the video checkpoint with the last simulated planning observation of that
round. Net damage is the change to the next observation or the signed terminal
HP. Time within the round can differ. Missing and post-elimination samples
are excluded from metric denominators. Independent runs have different shops,
opponents and actions, so these gaps describe trajectories. They cannot
establish prediction accuracy for a particular fight. Do not train on a
future observation, post-match settlement or the reference file.

If final HP is inferred, set `terminal_inferred` to `true`. The last transition
is then unscored. Use stable HP before damage and after all damage ticks.
A PvP row can include a `fight` with `time` in absolute video seconds (fractions
allowed) and `survivors`, the visible enemy count at fight end. A win has zero
enemy survivors. For draws use zero and `"draw": true`. Store an earlier reading
as `first_time` and `first_count` when reviewing a frame. If a body might be a
summon, `possible_summons` gives a separate what-if score. For example,
[Rock can summon an additional unit](https://teamfighttactics.leagueoflegends.com/en-us/news/media/tft-set-19-prismatic-tour-overview/).
Identity and player damage eligibility require independent evidence.

`settlement.exact` uses the reviewed counts and excludes unobserved transitions.
`initial_exact` preserves first readings and `alternative_exact` tests the
summon hypothesis. `projected_final_hp` subtracts PvP losses from starting HP
without resetting to later samples. It ignores healing and PvE losses and
becomes unavailable after a missing fight. Compare coverage with `pvp_rounds`,
`annotated` and `checked`. The independent metric `pvp_hp_drop_exact` uses only
the overlap with a still-active simulated seat. A correct zero can simply
mean both players won against different opponents.

## Lineup tests

Optionally include a `lineup` at the round level. Each starting piece is
`[key, stars, cell]`, with cells 0–27 in that side's own view. Cell zero is
front left. The right side rotates automatically. The timestamp must precede
the recorded fight end. Optional `fight.dealt` is the observed damage for
each left unit in deployment order. Omit it if any component is unknown.

```json
{
  "round": "2-1", "second": 110, "hp": 100,
  "lineup": {"time": 108.5, "left": [[1,1,21]], "right": [[0,2,3]], "left_speed": [21]},
  "fight": {"time": 122.3, "survivors": 1, "dealt": [243]}
}
```

Run `python -m s19sim probe reference.json --seeds 100`. Seeds run from 0
through 99 for every board. This removes shopping, leveling and pairing from
the comparison. The model only receives deployment, stage, enabled controls
and seed. Each fixture is one fight, regardless of the number of seeds.
Loss histograms include zero on a win. Unit damage is HP removed, and the
video scoreboard may count other sources, such as damage to shields.

Two independent controls are available for sensitivity tests.

- `--attack-counters` gives key 1 a three-attack counter in place of mana.
  Every third attack deals three times the model's physical attack and adds
  9% of base attack speed, rounded to hundredths. This approximates the
  [published attack cycle](https://tft.tools/info/units/da_gnar19).
- `--speed-stacks` enables a [7% base speed increase per elapsed second](https://tftcodex.com/items/guinsoo-s-rageblade.html)
  for the local cells listed in `lineup.left_speed` and `lineup.right_speed`.
  The bonus follows the unit after movement. This isolates the stacking effect.

The probes omit other equipment and augments. Most spells and trait bonuses
are generic. Record uncertainty in unit identity or position before comparing
outcomes. Keep any validation matches separate from calibration examples.

## Which unlocks can fire

The current client uses 94 distinct keys with [32 personal unlocks](https://teamfighttactics.leagueoflegends.com/en-au/news/media/tft-set-19-prismatic-tour-overview/). The [19.1C system table](https://www.littlebuddybot.com/zh/system-tables/) places 14, 13, 14, 13 and 8 ordinary keys in shop tiers 1 through 5. Keys 26, 28, 40 and 46 are ordinary. [A level-four shop](https://www.youtube.com/watch?v=_ph_s5ufCRc&t=130s) and [a second recording](https://www.youtube.com/watch?v=bj7z0FI-rY0&t=169s) contradict the old level-seven restriction on key 40. The normal pool holds 1,199 copies before reservations. The combined pool holds 1,615.

Three three-star units of the same one-cost key combine into one four-star unit. It still occupies 27 copies. This uses the [Riot 14.18 rule](https://teamfighttactics.leagueoflegends.com/en-sg/news/game-updates/teamfight-tactics-patch-14-18-notes/) and [current HP values](https://www.littlebuddybot.com/zh/set/). Four-star attack and ability scaling currently use three-star estimates. No ordinary higher-cost merge to four stars is enabled.

The 26 automatic paths in the default `client` profile below use the audited zero-based ordering. They approximate public trigger semantics. Item tests count equipped slots per holder. A loose Guard component stands in for a vest in the abstract market. Kills count defeated enemies. For heat, a takedown counts once per enemy to whom a unit dealt HP damage. Neutral fights and a ghost owner's extra appearance cannot earn PvP progress.

| Keys | Trigger |
| --- | --- |
| 31 | Fourth paid refresh before 2-4 |
| 39, 51, 57, 63, 66, 70, 71, 79 | Board checked at planning close. The [numeric group table](https://github.com/HayatoKanee/tft-s19-sim/blob/91968508268f31e6c3874d7337df82d14a74c3c1/s19sim/groups.py) specifies minimum level, distinct membership or summed highest stars per key. |
| 5, 16, 30, 47, 50, 56 | Holder, item slots, stars and level on the deployed board |
| 88, 92 | Front row occupancy or nine active multi-member traits at the required level |
| 24, 32, 64, 85 | Personal PvP totals for eligible casts, kills, allied HP damage while fielding key 65 and heat |
| 73 | Merge key 51 or 67 to at least two stars |
| 76, 77 | Collect 25 interest or deal 40 player damage while key 65 is deployed |
| 82 | End PvP with at least 85 gold at level 7 or higher |
| 91 | At level 8 or higher, win four or lose three consecutive PvP fights |

Six keys need external observations in `client`. In standalone offline reviews, `Player.record_review` accepts cumulative `charm_ms` (62), `earnings` (72), `cheers` (75), `band_members` and `strongest_43_damage` (90), `inspirations_pvp` (93), and the opening's `song_cells` (84). Missing signals grant nothing. Keys 71 and 72 are mutually exclusive. The default self-play environment has no source for these six signals. Do not inject manual reviews into a deterministic match trace.

The opt-in [season trial](season-trial.md) adds six event paths, keeps the previous 26 and includes Collab in the count of active traits for key 92. The trial uses the same supply and action IDs plus an optional instrument purchase at index 508. Its trigger counts are model outputs. The timings, item availability and reward handling still need independent checks.

The rightmost slot of the next refresh reserves one newly unlocked key. Multiple rewards queue in order. A depleted key waits for supply. An unowned offer ignored at refresh loses 20 percentage points of weight per shop down to 20%. Holding three or more copies of a gated tier 4 or 5 unit halves its weight while fewer than four live seats have access. The exact reduction curves and queue behavior are assumptions.

## Check local metadata

Use the English [unit metadata](https://ddragon.leagueoflegends.com/cdn/16.24.1/data/en_US/tft-champion.json) and [round metadata](https://ddragon.leagueoflegends.com/cdn/16.24.1/data/en_US/tft-stage-round-data.json) from the pinned distribution. Keep both files with their original filenames outside the repository or under ignored `local/`.

```sh
python -m s19sim audit local/
```

For the replay viewer, also include [trait metadata](https://ddragon.leagueoflegends.com/cdn/16.24.1/data/en_US/tft-trait.json). To enable Chinese names, repeat the three downloads using `zh_CN` in place of `en_US` and keep language folders separate. The viewer validates the sorted trait ID list before binding the 27 numeric groups. Only names are imported for display.

The auditor checks version, type, SHA-256 of normalized unit tuples, the Standard19 stage digest, costs, tiers and round classifications. It does not validate abilities, group membership, balance changes or fight outcomes. `s19sim.catalog.audit(pathlib.Path(folder))` returns the external ID for each index. Simulations need neither the files nor a network connection.
