# Combat rule checks

> **Historical study.** These measurements and command examples refer to the [earlier implementation](https://github.com/HayatoKanee/tft-s19-sim/tree/91968508268f31e6c3874d7337df82d14a74c3c1). See the [Rust guide](rust.md) and [current validation report](status-19.1c.md) for this checkout.

## Client baseline

The default CLI profile `client` uses `s19.1c-roles-v4`. The archived `client-v3` profile retains `s19.1c-roles-v3` for replay. The offline target is fixed. To check an installation, pass its root directory to `audit-client`. It reads `TFT/Engine/Build/Build.version` and fails on a missing or different build. A matching build verifies the 19.1 release. It cannot establish the active server hotfix.

The chosen 19.1C balance assumptions follow the [Chinese December 10 notice](https://lol.qq.com/news/detail.shtml?docid=1228742056498266157) ([archived text](https://www.d1sq.com/announcements/ann-lol-pc-d6b585334b4f)) and [Riot's December 8 update](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/). The recorded build is `Shipping.rls-19.1.0.6110175`. `patch_basis` stays `inferred`. The Data Dragon catalog has its own version, `16.24.1`.

The client audit checks the first K/DA threshold, starting mana for key 73, and health for keys 77 and 79. The [19.1C panel at 02:59](https://www.youtube.com/watch?v=XKVncSFquRs&t=179s) shows the revised 175 Fame target and a transition from 47 HP and 89/90 mana to 347 HP and 0/90 mana on frames 10772–10773 at 60 fps. The key 20 check starts with a ready cast. It verifies the 300 HP increase and reset in isolation. It leaves cast timing, the path to full mana, full-board outcomes and unimplemented effects unverified.

In the same recording, the player's health stays at 100 with no enemy survivors in [2-1](https://www.youtube.com/watch?v=XKVncSFquRs&t=124s) and falls from 100 to 96 with two enemy survivors in [2-2](https://www.youtube.com/watch?v=XKVncSFquRs&t=194s). These two checks use observed survivor counts as inputs. They test only the settlement calculation. Historical 19.1B timing windows remain available through `audit-rules --model roles-v3` and are excluded from the client audit.

```sh
python -m s19sim audit-rules --check
python -m s19sim audit-rules --model roles-v2
python -m s19sim run --seed 19 --check --compact --trace game-v3.jsonl
python -m s19sim replay game-v3.jsonl
```

The audit returns one record per condition, including its expected value, actual value, evidence category and source. Use `--check` for a nonzero exit status when any check fails. A pass means that the code satisfies the stated test. There is no percentage estimate of server fidelity in this result.

## Client revision 4

* The [19.1C tables](https://www.littlebuddybot.com/zh/set/) give speeds of 0.85 for keys 59 and 78. Third-star HP includes another 1,000 for four-cost units and 5,000 for five-cost units. The separate client table leaves historical stats unchanged.
* At the first guard breakpoint, the team receives 15 armor and magic resist. Members also receive 22. In [the recorded preparation panels](https://www.youtube.com/watch?v=RNj9XbgPKRk&t=97s) the resulting defenses for keys 21, 6 and 7 are 87, 77 and 40. The higher breakpoints still need independent review.
* For reviewed openings, `radiant_shojin`, `rageblade`, `swiftstriker` and `titan` are explicit item tags. Use the first three [items' numerical fields and effects](https://www.littlebuddybot.com/zh/set/) and the [19.1 balance update](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-19-1/) as references. Attack timing, stacking on HP damage after shields and the timing of health gains at full stacks are model choices. A stack grants extra maximum and current HP only at the threshold, preserving the amount already missing. The full-match draft still uses abstract component combinations.
* Probe and CLI odds are conditional frequencies under the chosen rules. A zero signed margin means a draw, with both players losing the stage base. The replay export uses known perks on both sides after verification. The pre-pairing scouting helper sees only the calling seat's perks.

## Where the rules come from

| Evidence | What the check covers | Limit |
| --- | --- | --- |
| [Riot 15.1](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-15-1-notes-2025/) | Attack mana by role, caster regeneration, preference for a fighter over an equally distant assassin | Specialists have separate resource rules. |
| [Riot 15.4](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-15-4-notes/) | Ranged opening selection before melee moves and Fighter speed of 5%, 10%, 20%, 30%, 30% at stages 2–6 | Applying an older patch to 19.1 is a hypothesis. Stage 1 and later stages use the nearest endpoint. |
| [Riot 16.1](https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-16-1/) | Assassin damage reduction of 15% against sources other than the current target | The test isolates the effect from equipment and armor. |
| [Set 19 ability summary](https://tft.ninja/sets/19/units/katarina) | Key 2 applies one area hit and one single-target hit. The split varies with star level. | The amount is scaled once and the remainder goes to the original target. The time gap is estimated. |
| [B1](https://www.youtube.com/watch?v=DL-G1oYvEd8&t=8552s) | Key 2's first two mana resets were near 3.3 and 6.7 seconds. The fixture uses the observed mana item. | The three-tick gap, one-second lock and fresh attack cycle are fitted assumptions. |
| [D2](https://www.youtube.com/watch?v=DL-G1oYvEd8&t=13094s) | A mana rise near 0.4 s precedes an apparent 35-damage impact near 0.74 s. The fixture holds the target still. | Camera alignment, travel distance and source attribution have uncertainty. A single sample cannot identify individual projectile speeds. |

The historical patch checks do not establish that every rule persisted. Treat a conflicting contemporary measurement as a reason to review the rule.

## What the engine chooses

* A tick lasts 0.25 s. The attack clock remains separate from projectile arrival. Ranged basic attacks and their on-hit effects wait one tick per started block of five hexes. Melee attacks skip that delay. Spell clocks remain independent. The server tick rate, windup distribution and random seed are unknown.
* Units choose from the same pre-movement board. An in-range target stays selected until unavailable. An approaching unit may choose again. Remaining ties use a stable seeded rank, with distance between hex centers as an extra melee criterion. A contested destination has one seeded winner. Separate random streams isolate movement, simultaneous impacts, attack crits, spell crits and special resource gains.
* Distinguishable openings receive a consistent orientation when sides are reversed. Perfectly identical sides have no intrinsic identity, so a single seed cannot guarantee that swapping those inputs reverses the outcome. Future equipment is excluded from the orientation decision.
* Within one impact tick, packets from each attacker stay in launch order. A dedicated random stream orders distinct attackers. The bodyguard aura and attacker counts for scaling armor last through the batch. Damage and eliminations happen before healing from dealt damage. Only surviving attackers heal. Other effects, including shields and debuffs, can still depend on packet order.
* A previously launched hit can land after its source dies. Key 2's second hit cannot jump to another enemy. The first hit can still damage adjacent enemies if the primary is defeated.

## Measured results on the 19.1B recording

On 24 manually reconstructed openings with seeds 0–99, v3 matched the recorded signed player damage in 1,416 of 2,400 runs. V2 matched 1,395. One board contributed 25 additional matches. The majority winner was correct on 19 of 24 boards for v3 and 20 for v2. All openings came from a [single recording](https://www.youtube.com/watch?v=DL-G1oYvEd8) and several assignments were uncertain. The final comparison reuses observations seen during development.

Twenty fights had both a duration window and readings for every survivor. V3 matched the survivors, time and measured health intervals together in 157 of 2,000 runs, concentrated on three boards. V2 matched 124. Only [one board](https://www.youtube.com/watch?v=DL-G1oYvEd8&t=13056s) had an exact final HP reading, and neither version reproduced it in 100 runs. Use v3 to diagnose event timing and consistency. The evidence is insufficient to recommend replacing a training baseline.

## Check a board before judging the resolver

Add optional `observed.opening` intervals to a [standalone lineup](combat.md#isolated-fights). This synthetic example deliberately assigns a melee range to a ranged unit.

```json
[
  {
    "id": "meter-example",
    "patch": "19.1C",
    "round": "2-1",
    "left": [[14, 1, 21]],
    "right": [[10, 1, 3]],
    "gear": [{"side": "left", "cell": 21, "item": "blue", "second": 0}],
    "observed": {
      "opening": [
        {"side": "left", "cell": 21, "mana_percent": [27, 28], "reach": [1, 1], "max_hp": [500, 500]}
      ]
    }
  }
]
```

```sh
python -m s19sim probe boards.json --lineups --model roles-v3 --opening-only --seeds 100
```

Inspect `cases[0].opening_check`. The example reports one conflict because the calculated reach is four. Values come from the deployed unit after opening effects, before movement or timed equipment. `mana_percent` is 100 times the current resource divided by its cap. A unit with no bar returns `null`. Use the resource check only for comparable bars. `max_hp` is in health points and `reach` is in hexes. All intervals include both ends.

These checks are diagnostic. They cannot change a decision, suppress a seed, choose a unit, or alter a prediction. Verify the recording, stars, positions, items and role before changing combat rules. Report the winner, signed player damage, surviving units, exact or interval HP and elapsed time separately. Keep the original forecasts when later observations reveal a mistaken lineup.
