"""Audit the offline profile against two user-supplied static data files."""

import hashlib
import json
from pathlib import Path

from .rules import AUGMENTS, COST, ROUNDS, TIER

VERSION = "16.24.1"
UNITS_SHA256 = "f2ff492b5862dbc8d79a6326ef08d57f9b174c1761212f18aadb0bf7ebbdcf45"
STAGES_SHA256 = "3738a6a57fc013a88b3780498b456dc207f90d11b4c695c975d811b4a219ed8b"


def digest(value: object) -> str:
    payload = json.dumps(value, sort_keys=True, separators=(",", ":"))
    return hashlib.sha256(payload.encode()).hexdigest()


def _load(folder: Path, kind: str) -> dict:
    doc = json.loads((folder / f"{kind}.json").read_text(encoding="utf-8-sig"))
    if doc["version"] != VERSION or doc["type"] != kind:
        raise ValueError(f"expected {kind} version {VERSION}")
    return doc["data"]


def audit(folder: Path) -> tuple[str, ...]:
    """Return stable ID by numeric index. Names and images are never read into the model."""
    data = _load(folder, "tft-champion")
    units = sorted((row["cost"], row["tier"], key) for key, row in data.items())
    if any(key != row["id"] for key, row in data.items()) or digest(units) != UNITS_SHA256:
        raise ValueError("roster mismatch, refusing to remap numeric IDs")
    if [(cost, tier) for cost, tier, _ in units] != list(zip(COST, TIER)):
        raise ValueError("profile has different costs or tiers")
    stages = _load(folder, "tft-stage-round-data")["Standard19"]["stages"]
    if digest(stages) != STAGES_SHA256:
        raise ValueError("unexpected Standard19 schedule")
    for rnd in ROUNDS:
        kind = stages[str(rnd.stage)]["rounds"][str(rnd.number)]["name"]
        if (kind == "DA_Round_Augment") != (rnd in AUGMENTS):
            raise ValueError(f"augment marker mismatch at {rnd.label}")
        if (kind in ("DA_Round_Augment", "DA_Round_Combat")) != rnd.pvp:
            raise ValueError(f"combat marker mismatch at {rnd.label}")
    return tuple(key for _, _, key in units)
