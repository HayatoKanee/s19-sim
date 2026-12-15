# Contributing

Welcome! Reports and pull requests in English or Chinese are welcome. 中文或英文都可以，提供可复现的小例子也很有帮助。

## Start with one observation

- [Combat mismatch](https://github.com/HayatoKanee/tft-s19-sim/issues/new?template=combat_mismatch.md) — use one anonymized opening and the earliest point where you can tell the simulation differs. A wrong first target is often easier to investigate than a wrong winner.
- [Rule evidence](https://github.com/HayatoKanee/tft-s19-sim/issues/new?template=rule_evidence.md) — isolate one threshold, trait, item, augment or interaction. A pair of cases on opposite sides of a threshold is especially useful.
- For a first patch, add a regression case to an existing test file, check a documented command or improve an explanation in [中文](docs/zh.md). The [fidelity notes](docs/fidelity.md) identify open questions.

## Work locally

Use Python 3.11 or newer from the checkout. The core suite and a checked match run offline with the standard library.

```sh
python -m unittest discover -s tests
python -m s19sim audit-rules --check
python -m s19sim run --profile client --seed 19 --games 1 --check --compact
```

For a focused test use `python -m unittest discover -s tests -p "test_odds.py"`. Optional video processing dependencies are listed in [the validation guide](docs/validation.md). When changing Python code, check it with `ruff check s19sim tests` and `ruff format --check s19sim tests`.

## Keep results reproducible

Record the patch, profile, revision, seed range and command. State which values were observed, inferred or unknown. Use stable numeric keys and [board coordinates](docs/combat.md#isolated-fights). A missing item or ambiguous position can change an entire fight.

For a rule change, include a source or label the assumption, a small failing case, and at least one example where the condition should stay inactive. Keep profile IDs and action indices stable for compatible traces. Version the profile when transition behavior changes. Use dedicated random streams so adding a policy decision cannot shift another seat's random generator.

For a new contest, start with paired board snapshots and held-out outcomes. Report the number of matches and the prediction error against the built-in proxy. Count distinct games and fights separately from simulator draws. Keep development and evaluation games separate. To contribute blind evidence, share the opening first and withhold the outcome until predictions are frozen. Mark any already inspected result as development evidence.

## Keep private material local

Share only small original numeric examples, public source links where permitted and aggregate measurements. Keep raw external data, account identifiers, game assets, recordings, credentials and checkpoints out of issues, pull requests and commits. Save local artifacts under the ignored `local/` directory. Review `git diff --cached` before submitting.
