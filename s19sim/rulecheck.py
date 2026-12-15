"""Executable checks of combat assumptions. No recording or network access required."""

from random import Random

from .baseline import CLIENT, DEFAULT_MODEL, PATCH, target_fields
from .duel import HZ, SWING, Packet, _side
from .formation import Piece
from .gear import Equip
from .ordered import ClientEncounter, OrderedEncounter
from .refined import RefinedEncounter
from .rules import damage_schedule, player_loss
from .stats import TABLE

ENGINES = {
    DEFAULT_MODEL: ClientEncounter,
    "roles-v2": RefinedEncounter,
    "roles-v3": OrderedEncounter,
}
_PATCH = (
    "https://teamfighttactics.leagueoflegends.com/en-us/news/game-updates/teamfight-tactics-patch-"
)
SOURCES = {
    "15.1": _PATCH + "15-1-notes-2025/",
    "15.4": _PATCH + "15-4-notes/",
    "16.1": _PATCH + "16-1/",
    PATCH: _PATCH + "19-1/",
    "panel": "https://www.youtube.com/watch?v=XKVncSFquRs&t=179s",
    "2-1": "https://www.youtube.com/watch?v=XKVncSFquRs&t=124s",
    "2-2": "https://www.youtube.com/watch?v=XKVncSFquRs&t=194s",
    "D2": "https://www.youtube.com/watch?v=DL-G1oYvEd8&t=13094s",
    "B1": "https://www.youtube.com/watch?v=DL-G1oYvEd8&t=8552s",
    "two_hits": "https://tft.ninja/sets/19/units/katarina",
}


def _scene(engine, left=((10, 3),), right=((10, 3),), *, stage=2, seed=0):
    rng = Random(seed)

    def team(rows, away):
        return _side(
            tuple(Piece(k, 1, c) for k, c in rows),
            away,
            stage,
            (),
            100,
            frozenset(),
            rng,
            fighter_percent=engine.fighter_percent(stage),
        )

    return engine(team(left, False), team(right, True), rng)


def _opening(engine, enemy_keys, seed=0):
    # Both enemy cells are three hexes away before the first movement.
    f = _scene(engine, ((14, 16),), ((enemy_keys[0], 4), (enemy_keys[1], 5)), seed=seed)
    f.step(1)
    target = f.units[0].target
    return f.units[target].key if target >= 0 else -1


def _mutual(engine, first):
    f = _scene(engine)
    for unit in f.units:
        unit.maximum, unit.hp, unit.guard, unit.omnivamp = 500, 100, 0, 100
    f.settle_hits([Packet(i, 1 - i, 100, False) for i in (first, 1 - first)])
    return [u.hp for u in f.units]


def _rolls(engine, noise):
    f = _scene(engine, ((10, 2), (10, 3)))
    if noise:
        f.settle_moves({23: [0, 1]})
        for _ in range(17):
            f.critical(1)
            f.critical(0, spell=True)
            f.counter_gain(0)
    return [f.critical(0) for _ in range(64)]


def _impact(engine):
    # A synthetic ranged attack at five hexes with the measured opening speed
    # bonus. Isolate its timing by holding the other unit still.
    f = _scene(engine, ((16, 21),), ((0, 3),))
    shooter, target = f.units
    f.equip(Equip(0, 0, "gambler", 24))
    f.equip(Equip(0, 0, "instrument"))
    target.stun = 10 * HZ
    first = None
    for tick in range(1, 3 * HZ + 1):
        f.step(tick)
        if first is None and shooter.action == "attack":
            first = tick / HZ
        if shooter.dealt:
            return [first, tick / HZ]
    return [first, None]


def _two_hits(engine):
    f = _scene(engine, ((2, 3),), ((10, 3), (10, 4), (10, 26)))
    f.units[0].target = 1
    f.cast(0, [1, 2, 3])
    return [[[p.target, p.raw] for p in packets] for _, packets in sorted(f.pending.items())]


def _cast_times(engine):
    f = _scene(engine, ((2, 3),))
    f.equip(Equip(0, 0, "shojin"))
    f.events = []
    target = f.units[1]
    target.stun = 10 * HZ
    target.hp = target.maximum = 5000
    for tick in range(1, 7 * HZ + 1):
        f.step(tick)
    return [e.tick / HZ for e in f.events if e.kind == "cast" and e.index == 0]


def _client_checks(engine, check) -> None:
    check("key73_mana", [50, 180], [TABLE[73].start, TABLE[73].cap], PATCH)
    check("key77_key79_hp", [1300, 1250], [TABLE[77].hp[0], TABLE[79].hp[0]], PATCH)
    f = _scene(engine, ((7, 3), (19, 4), (42, 2)))
    check("kda_first_tier_caps", [37, 74, 28], [u.cap for u in f.units[:3]], PATCH)
    # Frames 10772/10773 at 60 fps. Isolate the effect once ready.
    # The preceding 89/90 display cannot identify the triggering resource event.
    f = _scene(engine, ((20, 3),))
    u = f.units[0]
    u.hp, u.mana, u.target = 47, u.cap, 1
    f.cast(0, [1])
    check("key20_cast_hp_mana_cap", [347, 0, 90], [u.hp, u.mana, u.cap], "panel")

    # Observed enemy survivors are inputs here. These do not test the winner.
    base = damage_schedule(CLIENT)[2]
    for label, survivors, before, after in (("2-1", 0, 100, 100), ("2-2", 2, 100, 96)):
        check(f"hp_after_{label}", after, before - player_loss(base, survivors), label)


def audit_rules(model: str = "roles-v3") -> dict:
    """Run small controlled fixtures. Passing verifies the model's contracts only."""
    if model not in ENGINES:
        raise ValueError("unknown rules model")
    engine = ENGINES[model]
    checks = []

    def check(name, expected, actual, source=None):
        basis = "simulation"
        if source == PATCH:
            basis = "target_patch"
        elif source == "panel":
            basis = "isolated_cast"
        elif source in ("2-1", "2-2"):
            basis = "observed_survivors"
        elif source in ("D2", "B1"):
            basis = "recording_window"
        elif source == "two_hits":
            basis = "published_summary"
        elif source:
            basis = "historical_patch"
        checks.append(
            {
                "rule": name,
                "basis": basis,
                "source": source,
                "expected": expected,
                "actual": actual,
                "passed": actual == expected,
            }
        )

    check(
        "tank_before_fighter", [9, 9], [_opening(engine, pair) for pair in [(9, 2), (2, 9)]], "15.4"
    )
    check(
        "fighter_before_assassin",
        [2, 2],
        [_opening(engine, pair) for pair in [(2, 36), (36, 2)]],
        "15.1",
    )
    mana = []
    for key in (10, 2, 36, 16, 14):
        f = _scene(engine, ((key, 3),))
        u = f.units[0]
        u.mana, u.target, u.charge = 0, 1, SWING
        f.basic(0)
        mana.append(u.mana)
    check("mana_per_attack_tank_fighter_assassin_marksman_caster", [5, 10, 10, 10, 7], mana, "15.1")
    f = _scene(engine, ((14, 3),))
    caster = f.units[0]
    caster.stun, caster.mana = HZ + 1, 0
    for tick in range(1, HZ + 1):
        f.step(tick)
    check("caster_regen_per_second", 2, caster.mana, "15.1")
    speed = TABLE[2].speed
    check(
        "fighter_tempo_stages_2_to_6",
        [speed + round(speed * p / 100) for p in (5, 10, 20, 30, 30)],
        [_scene(engine, ((2, 3),), stage=s).units[0].tempo for s in range(2, 7)],
        "15.4",
    )
    f = _scene(engine, ((36, 3),), ((10, 3), (10, 4)))
    v = f.units[0]
    v.guard, v.target = 0, 1
    for source in (1, 2):
        f.resolve(Packet(source, 0, 100, False))
    check("assassin_target_and_other_damage", [100, 85], [u.dealt for u in f.units[1:]], "16.1")
    check("area_then_primary", [[[1, 120], [2, 120]], [[1, 240]]], _two_hits(engine), "two_hits")
    if model == DEFAULT_MODEL:
        _client_checks(engine, check)
    else:
        # Historical 19.1B windows include engine quantization and video alignment error.
        for name, sample, windows, source in (
            ("first_ranged_release_and_impact", _impact(engine), [[0.25, 0.5], [0.5, 1.0]], "D2"),
            ("first_two_casts", _cast_times(engine), [[3.0, 3.6], [6.4, 7.0]], "B1"),
        ):
            ok = len(sample) == len(windows) and all(
                x is not None and lo <= x <= hi for x, (lo, hi) in zip(sample, windows, strict=True)
            )
            check(name, True, ok, source)
            checks[-1].update(seconds=sample, windows=windows)
    check("same_tick_lethal_healing", [[0, 0], [0, 0]], [_mutual(engine, i) for i in (0, 1)])
    check("independent_crit_stream", True, _rolls(engine, False) == _rolls(engine, True))
    tied = {_opening(engine, (9, 10), seed) for seed in range(64)}
    check("both_equal_role_targets_reachable", [9, 10], sorted(tied))
    contested = set()
    for seed in range(64):
        f = _scene(engine, ((10, 2), (10, 3)), seed=seed)
        f.settle_moves({23: [0, 1]})
        contested.add(tuple(i for i, u in enumerate(f.units) if u.cell == 23))
    check("contested_hex_has_one_winner", [[0], [1]], [list(row) for row in sorted(contested)])
    sources = {c["source"] for c in checks}
    return {
        "model": model,
        **(target_fields(CLIENT) if model == DEFAULT_MODEL else {}),
        "ticks_per_second": HZ,
        "sources": {k: v for k, v in SOURCES.items() if k in sources},
        "passed": sum(c["passed"] for c in checks),
        "total": len(checks),
        "checks": checks,
        "unverified": [
            "19.1 server tick rate",
            "server seed and tie distribution",
            "movement arbitration",
            "individual windup and projectile speeds",
            "same-tick effects and death ordering",
        ],
    }
