"""Pinned offline target. The build identifies a release, not a server hotfix."""

import json
from pathlib import Path

PATCH = "19.1C"
TFT_BUILD = "Shipping.rls-19.1.0.6110175"
CLIENT_V3 = f"s{PATCH.lower()}-roles-v3"
CLIENT = f"s{PATCH.lower()}-roles-v4"
SEASON = f"s{PATCH.lower()}-season-v1"
CURRENT_PROFILES = (CLIENT, SEASON)
CLIENT_PROFILES = (CLIENT_V3, *CURRENT_PROFILES)
DEFAULT_MODEL = "client"
KDA_REDUCTION = 8


def target_fields(profile: str) -> dict:
    """Leave headers and reports for historical profiles unchanged."""
    if profile not in CLIENT_PROFILES:
        return {}
    return {"patch": PATCH, "client_build": TFT_BUILD, "patch_basis": "inferred"}


def audit_client(root: Path) -> dict:
    """Read only release metadata. Never auto-select new rules after an update."""
    path = root / "TFT" / "Engine" / "Build" / "Build.version"
    doc = json.loads(path.read_text(encoding="utf-8-sig"))
    build = doc.get("BuildVersion") if isinstance(doc, dict) else None
    if build != TFT_BUILD:
        raise ValueError(f"expected TFT build {TFT_BUILD}, found {build!r}")
    return {"profile": CLIENT, **target_fields(CLIENT), "installed_build": build}


def check_sources(source: dict | list) -> None:
    """Require an explicit patch per standalone row or a shared recording tag.

    Walk only the containers holding observations. A nested tag can confirm its
    parent but must never silently override it.
    """

    def check(row: dict, where: str, *, required: bool = False) -> None:
        if not isinstance(row, dict):
            raise TypeError(f"{where} must be an object")
        if required or "patch" in row:
            tag = row.get("patch")
            if not isinstance(tag, str) or tag.strip().upper() != PATCH:
                raise ValueError(f"{where} requires patch {PATCH}, found {tag!r}")
        if "client_build" in row and row["client_build"] != TFT_BUILD:
            raise ValueError(f"{where} requires TFT build {TFT_BUILD}")
        for key in ("lineup", "fight", "observed"):
            if key in row:
                check(row[key], f"{where}.{key}")

    if isinstance(source, list):
        for index, row in enumerate(source):
            check(row, f"board[{index}]", required=True)
        return
    check(source, "recording", required=True)
    for key in ("rounds", "fights"):
        for index, row in enumerate(source.get(key, ())):
            check(row, f"{key}[{index}]")
