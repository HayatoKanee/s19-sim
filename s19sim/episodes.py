"""Record per-seat pre-action samples and verify them by deterministic replay."""

import json
from collections import Counter
from collections.abc import Callable, Sequence
from typing import NamedTuple, TextIO

from .baseline import target_fields
from .game import Game
from .player import Observation
from .policies import Policy
from .rules import MATCH_PROFILES, PROFILE, SEATS, TACTICAL, TACTICAL_V2

SCHEMA = "s19sim/1"


class Result(NamedTuple):
    placements: tuple[int, ...]
    decisions: int
    rounds: int
    capped: int


def _pack(row: dict) -> str:
    return json.dumps(row, sort_keys=True, separators=(",", ":"), allow_nan=False)


def _row(obs: Observation, action: int) -> dict:
    row = obs._asdict()
    if obs.phase is None:
        del row["phase"]
    else:
        row["phase"] = obs.phase._asdict()
    if obs.progress is None:
        del row["progress"]
    else:
        row["progress"] = obs.progress._asdict()
    if obs.season is None:
        del row["season"]
    else:
        row["season"] = obs.season._asdict()
    if obs.bag is None:
        del row["bag"]
    return {"observation": row, "action": action}


def _header(seed: int, profile: str, compact: bool = False) -> dict:
    return {
        "schema": "s19sim/4"
        if profile in MATCH_PROFILES
        else {TACTICAL: "s19sim/2", TACTICAL_V2: "s19sim/3"}.get(profile, SCHEMA),
        "profile": profile,
        **target_fields(profile),
        "seed": seed,
        **({"frames": False} if compact else {}),
    }


def _turn(samples: list, fights: tuple, game: Game) -> dict:
    record = {"samples": samples, "fights": fights}
    if game.settlement is not None:
        record["settlement"] = game.settlement
    return record


def _result(game: Game, decisions: int, capped: int) -> Result:
    return Result(tuple(game.placements), decisions, game.index + 1, capped)


def play(
    seed: int,
    policies: Sequence[Policy],
    *,
    trace: TextIO | None = None,
    check: bool = False,
    profile: str = PROFILE,
    compact: bool = False,
    unlock_counts: Counter[int] | None = None,
) -> Result:
    if len(policies) != SEATS:
        raise ValueError("expected eight policies")
    game = Game(seed, profile=profile, capture_frames=trace is not None and not compact)
    decisions = capped = 0
    if trace is not None:
        print(_pack(_header(seed, profile, compact)), file=trace)
    while not game.done:
        samples, actions = [], {}
        for seat in game.ready:
            obs = game.observe(seat)
            action = policies[seat](obs)
            actions[seat] = action
            capped += int(obs.remaining == 1 and action != 0)
            if trace is not None:
                samples.append(_row(obs, action))
        fights = game.step(actions)
        decisions += len(actions)
        if check:
            game.check()
        if trace is not None:
            print(_pack(_turn(samples, fights, game)), file=trace)
    result = _result(game, decisions, capped)
    if unlock_counts is not None:
        # Only completed episodes contribute. Each seat can unlock a key once.
        unlock_counts.update(key for p in game.players for key in p.unlocked)
    if trace is not None:
        print(_pack(result._asdict()), file=trace)
    return result


def replay(trace: TextIO, *, on_turn: Callable[[dict], None] | None = None) -> Result:
    """Replay one complete episode. Reject missing, extra or inconsistent samples."""
    header = json.loads(trace.readline())
    seed = header["seed"]
    profile = header["profile"]
    compact = header.get("frames") is False
    if type(seed) is not int or header != _header(seed, profile, compact):
        raise ValueError("unsupported trace header")
    game = Game(seed, profile=profile, capture_frames=not compact)
    decisions = capped = 0
    line = 1
    while not game.done:
        line += 1
        recorded = json.loads(trace.readline())
        samples, actions = [], {}
        for seat, sample in zip(game.ready, recorded["samples"], strict=True):
            obs = game.observe(seat)
            action = sample["action"]
            actions[seat] = action
            capped += int(obs.remaining == 1 and action != 0)
            samples.append(_row(obs, action))
        fights = game.step(actions)
        game.check()
        decisions += len(actions)
        if _pack(recorded) != _pack(_turn(samples, fights, game)):
            raise ValueError(f"replay mismatch at line {line}")
        if on_turn is not None:
            on_turn(recorded)
    result = _result(game, decisions, capped)
    if _pack(json.loads(trace.readline())) != _pack(result._asdict()) or trace.read().strip():
        raise ValueError("invalid episode footer or trailing records")
    return result
