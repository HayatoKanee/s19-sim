# What the model measures

The default `s19.1-economy-v1` profile isolates economic choices in an eight-seat market. The optional `s19.1-tactical-v1` profile shares the economy and replaces the fight model as described below. Always report the policy lineup, seed range, revision and contest model with results.

| Area | Evidence | Implementation and limits |
| --- | --- | --- |
| Unit indexing | [Static metadata documentation](https://developer.riotgames.com/docs/tft#data-dragon) | 94 keys sorted by cost, tier and stable ID. Four 7-gold entries use tier 5. Distinct IDs with equal display names stay distinct. |
| Round order | Standard19 schedule in the same distribution | 35 PvP rounds and 6 neutral planning rounds at most. Starts at 2-1 with three different one-cost units, 10 gold, 100 HP and level 3 with 2 XP. Skips the opening and carousel. Neutral rounds have no loot or fights. Augment dates are metadata only. |
| Shop and XP | [19.1 rules](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/) and [secondary odds table](https://www.tftclimb.com/cheatsheet/tft-shop-odds) | Five offers. Spend 2 to refresh or 4 for 4 XP. Level 7 to 8 requires 60 XP. Caps at level 10. Tier supply per key is 30, 25, 18, 10 or 9. Empty tiers have their weight redistributed. A lock skips one free refresh. |
| Ownership | [Shared pool and unlock rules](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/) | Offers reserve copies until released. All refreshing shops return stock before dealing in seeded order. Three copies merge recursively up to three stars. Full benches may buy an immediate merge. Sale refunds cost times copies, less one for upgraded units above one cost. |
| Unlocks | [Condition list](https://www.hexandroll.com/en/guides/tft-set-19-unlockable-champions/) and [group membership](https://tft.ninja/sets/19/units) | 58 ordinary keys and 36 gated keys. 16 conditions are modeled below. Membership and thresholds are community-sourced and may drift. |
| Income | Research assumptions | Each new planning round gives 5 gold, 2 XP, up to 5 interest and one bonus per streak threshold of 3, 5 and 6. PvP wins give 1 gold before interest. No special income sources. |
| Economy fights | Synthetic proxy in [combat.py](../s19sim/combat.py) | Score uses cost, stars, a small generic group bonus and seeded noise. There are no spell casts, pathfinding, targeting, actual trait effects, items, augments, encounter effects or hex positions. Stage and score gap determine damage. |
| Pairing and exit | Research assumptions | Random pairing each PvP round. One unmatched seat faces a copy of another board. Only the unmatched seat is affected. Simultaneous losses are ordered by final HP with seeded tie breaks. At 8-6 remaining seats are ranked by HP. |

## Tactical profile

These rules support controlled tests of movement and equipment. They are original assumptions. No held-out human outcomes have been used to calibrate them.

- **Position.** A `Piece` is `(key, stars, cell, items)`. The bench uses cell −1. A1 through G4 are cells 0 through 27 in row-major order, with row 1 facing the opponent. Deployment uses the first empty cell. Movement into an occupied cell swaps the occupants. The two battle halves use cells `28 + left_cell` and `27 - right_cell`. Odd zero-based rows shift right by half a cell.
- **Inventory.** A separate seeded random stream per seat grants two components at the start and one on each of 3-1 through 8-1. IDs 0–3 stand for Power, Guard, Vitality and Tempo. Two components on a piece combine in a single slot. IDs 4–13 enumerate the ten unordered pairs in [RECIPES](../s19sim/formation.py). Three slots can still accept a component that completes an existing pair. Items stay on benched units. Selling returns all items. A merge preserves the first deployed copy's cell, keeps completed pairs first and returns overflow to the inventory.
- **Fight.** [arena.py](../s19sim/arena.py) assigns one of three ranges by numeric group membership. Cost and stars set a base scale. Group counts provide a small generic bonus. Each tick, units choose the nearest enemy, breaking ties by HP then cell order. They attack within reach or try to step into a vacant neighboring cell closer to the target. Contested moves use a seeded draw. Both teams act before damage is applied. Overkill is excluded from damage totals. After elimination or 32 ticks, remaining HP decides the winner, with a seeded draw on ties. Player damage equals the stage baseline plus the winning survivor count, with a minimum bonus of one.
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

## Which unlocks can fire

The keys below use the audited zero-based ordering. These triggers approximate a subset of the public conditions.

| Keys | Trigger |
| --- | --- |
| 31 | Fourth paid refresh before 2-4 |
| 39, 40, 46, 51, 57, 63, 66, 70, 71, 79 | Board checked at planning close. The [numeric group table](../s19sim/groups.py) specifies minimum level, distinct membership or summed highest stars per key. Key 40 uses two active groups out of three. |
| 73 | Merge key 51 or 67 to at least two stars |
| 76, 77 | Collect 25 interest or deal 40 player damage while key 65 is deployed |
| 82 | End PvP with at least 85 gold at level 7 or higher |
| 91 | At level 8 or higher, win four or lose three consecutive PvP fights |

The remaining 20 keys stay locked. Several depend on specific game items, positioning or abilities that the abstract rules cannot verify. No substitute trigger grants them. The rightmost slot of the next refresh reserves one newly unlocked key. Multiple rewards queue in order. A depleted key waits for supply. An unowned offer ignored at refresh loses 20 percentage points of weight per shop down to 20%. Holding three or more copies of a gated tier 4 or 5 unit halves its weight while fewer than four live seats have access. The exact reduction curves and queue behavior are assumptions.

## Check local metadata

Use the English [unit metadata](https://ddragon.leagueoflegends.com/cdn/16.24.1/data/en_US/tft-champion.json) and [round metadata](https://ddragon.leagueoflegends.com/cdn/16.24.1/data/en_US/tft-stage-round-data.json) from the pinned distribution. Keep both files with their original filenames outside the repository or under ignored `local/`.

```sh
python -m s19sim audit local/
```

For the replay viewer, also include [trait metadata](https://ddragon.leagueoflegends.com/cdn/16.24.1/data/en_US/tft-trait.json). To enable Chinese names, repeat the three downloads using `zh_CN` in place of `en_US` and keep language folders separate. The viewer validates the sorted trait ID list before binding the 27 numeric groups. Only names are imported for display.

The auditor checks version, type, SHA-256 of normalized unit tuples, the Standard19 stage digest, costs, tiers and round classifications. It does not validate abilities, group membership, balance changes or fight outcomes. `s19sim.catalog.audit(pathlib.Path(folder))` returns the external ID for each index. Simulations need neither the files nor a network connection.
