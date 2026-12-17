# Evidence for the 19.1C experiment

The pinned release family is consistent with the intended hotfix. The exact hotfix is inferred. The 16.24.1 display pack only supplies labels and pictures.

## Accuracy is still open

These are retrospective development measurements on 17 previously inspected openings. They reuse recordings seen during calibration. All five independent acceptance checks remain open.

| Measure | Target | Development evidence | Important limitation |
| --- | ---: | ---: | --- |
| Path and position | ≥95% | 219/219 moving units, 562/562 sampled positions | Early observations cover only part of a fight. |
| First cast mean absolute error | ≤250 ms | 322.66 ms across 93 comparable first casts | Tank timing contributes most of the error. |
| Individually verifiable damage | ≤5% error | Insufficient independent hits | Shield changes, simultaneous hits and rounding need separate observations. |
| First target | ≥90% | 131/135, 97.04% | Four mismatches remain in the original labels. |
| Independent full-lineup winners | ≥85% | 15/17, 88.24% | This is a small, previously seen sample. |

The 250 ms clock limits temporal resolution. New validation needs independently chosen full lineups, verified starting effects, separately withheld outcomes and frame-aligned contact observations. Report unknowns explicitly. Repeated random seeds on one opening do not increase the count of independent fights.

## What has been checked

- The numerical catalog has 94 unit keys, 174 inventory entries and 350 augment entries. These counts describe implementation coverage. Trigger timing, summons, equipment effects, stacking order and individual ability branches still require independent confirmation.
- [Legacy regression tests](../tests/legacy.rs) match canonical hashes for 17 complete client-v4 policy episodes. Those fixtures and the 17 development openings above are separate datasets. The season profile is a distinct experiment.
- For each of the two synthetic example batches, `verify-damage` with 128 seeds matched the archived audit totals. That is 47,818 packets for resistance and 45,209 for bias and instruments. The verifier recalculates resistance, durability, flat block, shield absorption, HP loss, overkill and alternate grouped displays using rational arithmetic.
- Seed 19 with the baseline season policy produced 40 rounds, 1,241 decisions and 132 fights, including neutral rounds. The optional report regenerated all combat frames from a compact trace. Round 4-1 has 67 elapsed ticks plus the initial board.
- [Core tests](../tests/client.rs) check replay integrity, opening movement, attack flight and cast timing. Tests for numeric panels, gear and rule interactions live next to their Rust modules.

## Open modeling decisions

The season implementation covers interest, shared pools, draft, armories, recorded or sampled choices, quests and board effects. Some probabilities and event timings are modeled assumptions. In particular, bag-only economy triggers, temporary holder choices, ties in movement and target selection, delayed effects and multi-packet display grouping need more independent checks. See the detailed [season](season-19.1c.md) and [combat](calibration-19.1c.md) research notes.

For historical measurements see the [pre-migration documentation](https://github.com/HayatoKanee/tft-s19-sim/tree/91968508268f31e6c3874d7337df82d14a74c3c1/docs). Its commands refer to the earlier implementation.
