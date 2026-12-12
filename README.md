# s19-sim

An offline, eight-seat market simulator for Set 19 economy research. Test a policy against seven opponents, inspect its legal choices, and reproduce a surprising result one decision at a time. Python 3.11+ with no runtime dependencies.

**Scope of v0.2** · The model starts at 2-1. It tracks a finite shared market, per-seat unlocks, gold, XP, shop locks, merges, lineups, HP and placement. Combat uses a replaceable **synthetic** score. Placements measure performance inside this model only. Read the [fidelity notes](docs/fidelity.md) before training.

[中文说明](docs/zh.md) · [Rules and sources](docs/fidelity.md) · [Contributing](CONTRIBUTING.md)

## Reproduce a match

From a checkout, run these commands without installing anything. Use a new filename for each trace.

```sh
python -m s19sim run --seed 19 --check --trace match.jsonl
python -m s19sim replay match.jsonl
python -m s19sim run --games 100 --seed 19 --policy baseline --opponents random --check
python -m unittest discover -s tests
```

For a console command, install with `python -m pip install .` and use `s19sim run`. The CLI reports seat 0 separately. Averaging placement across every seat always gives 4.5. The included `baseline`, `random` and `hold` policies are sanity checks. In particular, random actions often dismantle a useful lineup.

## Inspect a replay

```sh
python -m s19sim view match.jsonl --out replay.html
```

Open the exported file directly in a browser. Select a seat, jump to a round, then use the left and right arrow keys to move between that player's decisions. The highlighted slot is the target of the selected action. Each step shows the state **before** the decision. The round outcome and final placement are post-match information. Board order does not represent position.

The simulator studies economic decisions in Teamfight Tactics (TFT) Set 19. For readable unit and group names, optionally pass `--data local/ddragon`. In that folder, create `zh_CN` and/or `en_US` subfolders with the matching [16.24.1 metadata](docs/fidelity.md#check-local-metadata). Each locale needs `tft-champion.json`, `tft-stage-round-data.json` and `tft-trait.json`. With both languages present the viewer offers a language switch. Without a catalog it uses numeric keys. Only the local HTML contains imported names. Keep generated reports private if the input trace or metadata cannot be shared.

## Plug in a policy

```python
from s19sim import ACTIONS, END, Game
from s19sim.policies import baseline


def choose(obs):
    # Example policy. The mask contains global action IDs, including end.
    for action in obs.legal:
        if ACTIONS[action].kind == "buy":
            return action
    return END


game = Game(seed=19)
while not game.done:
    actions = {}
    for seat in game.ready:
        view = game.observe(seat)
        actions[seat] = choose(view) if seat == 0 else baseline(view)
    fights = game.step(actions)
print(game.placements)  # indexed by seat, 1 wins
```

- Every ready seat submits one integer action ID per step. All IDs are checked before mutation. A seat that ends planning waits for the others. The environment advances when everyone has ended or reached 32 actions.
- `ACTIONS` has 137 entries. `obs.legal` lists allowed IDs. Board and bench indices refer to the current compact lists. `swap` takes the bench index first. Unit tuples contain a numeric key and star level. Use `group_counts(view.board)` for the 27 group counts.
- Observations are immutable snapshots. Opponent tuples contain seat, HP, level and board. Shop contents, exact gold, bench, future pairings and the market ledger stay out of opponents' views. Pass only the observation to your agent.
- To replace the contest, pass `resolve=fn` to `Game`. The function accepts two board tuples, stage and a dedicated random stream. Return nonzero signed integer damage, positive if the left side wins. The bundled recorder supports the default contest.

## Data for offline learning

Use `s19sim.episodes.play(seed, policies, trace=file, check=True)` with eight callables. The JSONL header stores the seed and profile. Each step holds a batch of pre-action observations, chosen IDs and the subsequent fights. Fight fields are left seat, right seat, ghost flag and signed damage. The footer holds placements, decision count, planning rounds and forced stops.

Use **only the individual observation** as policy input. Other samples in the batch belong to other players. Outcomes and the seed can leak information. Split datasets by match. A trace is synthetic and contains no human play. Replay re-executes saved actions and checks each observation, fight and result. It checks consistency. It cannot establish who created a trace. Pin the code revision and Python version for repeatable experiments.

## License

Original code is available under [Apache-2.0](LICENSE). No external assets, client files, upstream training code or model weights are distributed. This is an independent research project. Riot Games does not sponsor or endorse it. Third-party names and external data remain with their respective owners.
