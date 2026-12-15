# Mid and late game audit

## Development sample, 19.1C

We selected 3-1, 4-1 and 5-1 in each of the five [previously examined games](validation.md#1-choose-the-games-before-inspecting-outcomes). They have a creator-declared patch. The game IDs follow the order in that guide. We sealed the initial predictions before reviewing outcomes from the new rounds. The sources and some visual references were already familiar from the opening work, so these are development diagnostics.

The recognizer accepted 71 identities across 170 candidate units. None of the 15 openings was complete automatically. For seven fights in three games we recorded provisional starting boards from pre-combat footage. Reasons for uncertainty include uncertain opposing identities, missing items, and unknown augments. Eight fights were excluded from the lineup experiment for camera or deployment ambiguity. All seven provisional boards have unresolved limitations. **Zero fully verified opening pairs** were available here.

### Opening forecasts

This table uses the original client v4 resolver, including measured gear. Each row has 1,000 simulator draws. Signed loss is positive when the left player wins and negative when the right player wins. These are outcomes from seven fights, regardless of the number of draws.

| Game | Round | Left win estimate | Modal signed loss | Recorded signed loss | Exact fraction of draws |
| --- | --- | ---: | ---: | ---: | ---: |
| G2 | 3-1 | 100% | +11 | +10 | 8.4% |
| G2 | 4-1 | 96.3% | +12 | −9 | 2.4% |
| G4 | 3-1 | 100% | +9 | +10 | 2.3% |
| G4 | 4-1 | 100% | +10 | −10 | 0% |
| G4 | 5-1 | 100% | +14 | +14 | 60.6% |
| G5 | 3-1 | 100% | +11 | +11 | 50.4% |
| G5 | 5-1 | 77.4% | +13 | +11 | 2.7% |

The majority prediction was correct in 5/7 fights. Predicting left every time also got 5/7. The modal signed result matched in 2/7. The per-fight three-class Brier score averaged 0.565, worse than 0.500 for a 50/50 left/right forecast in this draw-free sample. In particular, 1,000 identical simulated winners still yielded a wrong answer. There is no evidence of calibrated win probabilities here.

We separately sealed the two timing studies in the validation pipeline. The printed `score` summary weights games equally. The adjacent `by_stage` field in `results.json` shows the number of registered, excluded, simulated and labelled cases at each stage. Winner-only reviews contribute a Brier score. They do not enter signed loss scores.

### Conditional player damage

We separately read visible survivors and the two scoreboard readings. The question is how often the stage baseline plus the observed survivor count agrees with the recorded HP loss. One lethal 5-1 was excluded from this check because an elimination display can be clipped. Its explicit damage popup was still usable in the separate forecast review.

| Stage | Registered | Scored | Matches |
| --- | ---: | ---: | ---: |
| 3 | 5 | 5 | 5 |
| 4 | 5 | 5 | 4 |
| 5 | 5 | 4 | 3 |

Both exceptions involve the same opposing player in G3. The 4-1 board showed seven remaining bars, potentially including a summon, and a loss of six. The 5-1 board showed five bars and a loss of five. The damage popups and scoreboard agreed. Possible modifiers and summon eligibility remain unresolved. We kept both cases in the denominator. This check does not measure winner accuracy or survivors' remaining HP.

### What to try next

Post-review portrait matching suggests left cell 14 on G2 4-1 used key 25 instead of 52. A 200-draw spot check changed the estimate by one percentage point. Separately, four hypothetical opponent upgrade sets produced ranges of 42.7–96.3% and 55.6–100% across the two 4-1s with 1,000 draws each. The actual opponent choices remain unverified. Do not substitute the best-fitting scenario into the table.

The most useful new evidence would show both complete item loadouts, both augment lists and a clear result in a different game. Keep outcomes separate until the forecast archive has been sealed.

## How to reproduce the check on a new sample

Use the [blind workflow](validation.md) with `--rounds 3-1 4-1 5-1` when drafting a plan. Supply the corresponding donor stages before scanning. Keep all exclusions, use verified original timebases and check the deployment a few seconds earlier if the clock transition is late. Do not count a missing health bar as evidence of a death.

To test the settlement rule without guessing starting pieces, save an array of readings like the synthetic example below to `local/hud.json` and run `python -m s19sim.validation settlements local/hud.json local/losses.json`. Use one anonymized ID per match. The command uses only Python's standard library. It reports errors in HP, averages within games first and retains excluded rounds. A positive error means the rule overestimated the loss.

```json
[
  {
    "game": "A", "patch": "19.1C", "round": "4-1", "winner": "left",
    "survivors": 3, "loser_before": 92, "loser_after": 82,
    "board_evidence": "Three surviving bars in two settled frames",
    "hp_evidence": "Opponent scoreboard before combat and after the damage animation"
  },
  {
    "game": "A", "patch": "19.1C", "round": "5-1",
    "excluded": "Lethal result, final displayed HP clipped"
  }
]
```

Record one winning side, a positive nonlethal HP change and an independently counted winning roster. Exclude draws, duplicate or spectated boards, unresolved pairings, HP gains and cuts before settlement. Use fresh output paths. The script cannot verify the independence of two readings for you.
