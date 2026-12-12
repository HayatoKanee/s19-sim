# What the model measures

Profile `s19.1-economy-v1` isolates economic choices in an eight-seat market. Always report the policy lineup, seed range, revision and contest model with results.

| Area | Evidence | Implementation and limits |
| --- | --- | --- |
| Unit indexing | [Static metadata documentation](https://developer.riotgames.com/docs/tft#data-dragon) | 94 keys sorted by cost, tier and stable ID. Four 7-gold entries use tier 5. Distinct IDs with equal display names stay distinct. |
| Round order | Standard19 schedule in the same distribution | 35 PvP rounds and 6 neutral planning rounds at most. Starts at 2-1 with three different one-cost units, 10 gold, 100 HP and level 3 with 2 XP. Skips the opening and carousel. Neutral rounds have no loot or fights. Augment dates are metadata only. |
| Shop and XP | [19.1 rules](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/) and [secondary odds table](https://www.tftclimb.com/cheatsheet/tft-shop-odds) | Five offers. Spend 2 to refresh or 4 for 4 XP. Level 7 to 8 requires 60 XP. Caps at level 10. Tier supply per key is 30, 25, 18, 10 or 9. Empty tiers have their weight redistributed. A lock skips one free refresh. |
| Ownership | [Shared pool and unlock rules](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/) | Offers reserve copies until released. All refreshing shops return stock before dealing in seeded order. Three copies merge recursively up to three stars. Full benches may buy an immediate merge. Sale refunds cost times copies, less one for upgraded units above one cost. |
| Unlocks | [Condition list](https://www.hexandroll.com/en/guides/tft-set-19-unlockable-champions/) and [group membership](https://tft.ninja/sets/19/units) | 58 ordinary keys and 36 gated keys. 16 conditions are modeled below. Membership and thresholds are community-sourced and may drift. |
| Income | Research assumptions | Each new planning round gives 5 gold, 2 XP, up to 5 interest and one bonus per streak threshold of 3, 5 and 6. PvP wins give 1 gold before interest. No special income sources. |
| Fights | Synthetic proxy in [combat.py](../s19sim/combat.py) | Score uses cost, stars, a small generic group bonus and seeded noise. There are no spell casts, pathfinding, targeting, actual trait effects, items, augments, encounter effects or hex positions. Stage and score gap determine damage. |
| Pairing and exit | Research assumptions | Random pairing each PvP round. One unmatched seat faces a copy of another board. Only the unmatched seat is affected. Simultaneous losses are ordered by final HP with seeded tie breaks. At 8-6 remaining seats are ranked by HP. |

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

The remaining 20 keys stay locked. Several require item, position or ability events this model cannot observe. No substitute trigger grants them. The rightmost slot of the next refresh reserves one newly unlocked key. Multiple rewards queue in order. A depleted key waits for supply. An unowned offer ignored at refresh loses 20 percentage points of weight per shop down to 20%. Holding three or more copies of a gated tier 4 or 5 unit halves its weight while fewer than four live seats have access. The exact reduction curves and queue behavior are assumptions.

## Check local metadata

Use the English [unit metadata](https://ddragon.leagueoflegends.com/cdn/16.24.1/data/en_US/tft-champion.json) and [round metadata](https://ddragon.leagueoflegends.com/cdn/16.24.1/data/en_US/tft-stage-round-data.json) from the pinned distribution. Keep both files with their original filenames outside the repository or under ignored `local/`.

```sh
python -m s19sim audit local/
```

For the replay viewer, also include [trait metadata](https://ddragon.leagueoflegends.com/cdn/16.24.1/data/en_US/tft-trait.json). To enable Chinese names, repeat the three downloads using `zh_CN` in place of `en_US` and keep language folders separate. The viewer validates the sorted trait ID list before binding the 27 numeric groups. Only names are imported for display.

The auditor checks version, type, SHA-256 of normalized unit tuples, the Standard19 stage digest, costs, tiers and round classifications. It does not validate abilities, group membership, balance changes or fight outcomes. `s19sim.catalog.audit(pathlib.Path(folder))` returns the external ID for each index. Simulations need neither the files nor a network connection.
