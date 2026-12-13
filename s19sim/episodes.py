"""Record per-seat pre-action samples and verify them by deterministic replay."""

import json
from collections.abc import Callable, Sequence
from typing import NamedTuple, TextIO

from .game import Game
from .player import Observation
from .policies import Policy
from .rules import PROFILE, SEATS, TACTICAL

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
    if obs.bag is None:
        del row["bag"]
    return {"observation": row, "action": action}


def _header(seed: int, profile: str) -> dict:
    return {
        "schema": "s19sim/2" if profile == TACTICAL else SCHEMA,
        "profile": profile,
        "seed": seed,
    }


def _turn(samples: list, fights: tuple) -> dict:
    return {"samples": samples, "fights": fights}


def _result(game: Game, decisions: int, capped: int) -> Result:
    return Result(tuple(game.placements), decisions, game.index + 1, capped)


def play(
    seed: int,
    policies: Sequence[Policy],
    *,
    trace: TextIO | None = None,
    check: bool = False,
    profile: str = PROFILE,
) -> Result:
    if len(policies) != SEATS:
        raise ValueError("expected eight policies")
    game = Game(seed, profile=profile)
    decisions = capped = 0
    if trace is not None:
        print(_pack(_header(seed, profile)), file=trace)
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
            print(_pack(_turn(samples, fights)), file=trace)
    result = _result(game, decisions, capped)
    if trace is not None:
        print(_pack(result._asdict()), file=trace)
    return result


def replay(trace: TextIO, *, on_turn: Callable[[dict], None] | None = None) -> Result:
    """Replay one complete episode. Reject missing, extra or inconsistent samples."""
    header = json.loads(trace.readline())
    seed = header["seed"]
    profile = header["profile"]
    if type(seed) is not int or header != _header(seed, profile):
        raise ValueError("unsupported trace header")
    game = Game(seed, profile=profile)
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
        if _pack(recorded) != _pack(_turn(samples, fights)):
            raise ValueError(f"replay mismatch at line {line}")
        if on_turn is not None:
            on_turn(recorded)
    result = _result(game, decisions, capped)
    if _pack(json.loads(trace.readline())) != _pack(result._asdict()) or trace.read().strip():
        raise ValueError("invalid episode footer or trailing records")
    return result
