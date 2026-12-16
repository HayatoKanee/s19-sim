import tempfile
import unittest
from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path

from s19sim.validation.__main__ import main
from s19sim.validation.inventory import draft
from s19sim.validation.lobbies import select_lobby
from s19sim.validation.recognition import first_clock
from s19sim.validation.sources import digest, read, save, sha

FIRST = "2-1 2-2 3-1 4-1 5-2"
SECOND = "2-2 2-6 3-1 4-1 4-3"


def inputs(*lobbies):
    registry = {"recordings": []}
    games = {}
    for index, stream in enumerate(lobbies):
        name = chr(ord("A") + index)
        axis = {"frames": 10000, "fps": 59.94}
        registry["recordings"].append({"game": name, **axis})
        rows = []
        for n, label in enumerate(stream.split(), 1):
            rows.append(
                {
                    "round": label.lstrip("?"),
                    "frame": n * 100,
                    "opening": [],
                    "combat_clock": not label.startswith("?"),
                    "setup_steps": 5,
                }
            )
        games[name] = {**axis, "scanned_until": 10000, "candidates": rows}
    return registry, {"registry_sha256": digest(registry), "games": games}


class LobbyTests(unittest.TestCase):
    def test_preserve_frames_and_ids_and_stop_at_next_lobby(self):
        reg, raw = inputs(f"{FIRST} ?2-1 {SECOND} {FIRST}", FIRST)
        before = digest(raw)
        selected = select_lobby(reg, raw, 2)
        self.assertEqual(before, digest(raw))
        self.assertEqual(selected["selection"], {"number": 2, "source_scans_sha256": before})
        self.assertEqual(selected["games"]["A"]["lobby"]["observed_starts"], [100, 700])
        self.assertEqual(first_clock(selected, "A", "3-1", {}), (900, "automatic"))
        plan = draft(reg, selected, ["3-1", "4-1"])
        self.assertEqual(
            [(r["game"], r["frame"]) for r in plan["openings"]], [("A", 900), ("A", 1000)]
        )
        self.assertEqual(len(plan["excluded"]), 2)
        self.assertEqual({r["reason"] for r in plan["excluded"]}, {"Requested lobby not observed"})
        with self.assertRaisesRegex(ValueError, "override"):
            first_clock(selected, "A", "3-1", {"A": {"frame": 300, "reason": "First match"}})

    def test_duplicate_round_excluded_from_both_consumers(self):
        reg, raw = inputs(f"{FIRST} 2-1 2-2 3-1 3-1 4-1")
        selected = select_lobby(reg, raw, 2)
        plan = draft(reg, selected, ["3-1", "4-1"])
        [missing] = plan["excluded"]
        self.assertEqual(missing["reason"], "Ambiguous clock resets")
        self.assertEqual(
            first_clock(selected, "A", "3-1", {}, setup_clock=True), (None, missing["reason"])
        )
        self.assertEqual(plan["openings"][0]["frame"], 1000)

    def test_never_skip_unresolved_lobby(self):
        for stream in (
            f"{FIRST} 2-1 3-1 4-1 {SECOND}",
            f"{FIRST} 2-1 2-1 3-1 4-1 {SECOND}",
            f"{FIRST} 2-3 2-5 3-2 3-1 4-1 {SECOND}",
            f"2-1 2-2 3-1 {SECOND}",
            f"4-1 4-2 {SECOND}",
            f"{FIRST} 2-1",
        ):
            with self.subTest(stream=stream):
                reg, raw = inputs(stream)
                selected = select_lobby(reg, raw, 2)
                self.assertFalse(selected["games"]["A"]["candidates"])
                self.assertTrue(selected["games"]["A"]["lobby"]["excluded"])
                self.assertFalse(draft(reg, selected, ["3-1"])["openings"])

    def test_no_legacy_or_low_confidence_clock_fallback(self):
        reg, raw = inputs(f"{FIRST} 2-1 2-3 ?3-1 4-1")
        raw["games"]["A"]["candidates"][-2].pop("combat_clock")
        selected = select_lobby(reg, raw, 2)
        self.assertEqual(first_clock(selected, "A", "3-1", {}), (None, "Missing clock reset"))
        self.assertEqual(first_clock(selected, "A", "4-1", {}), (900, "automatic"))

    def test_reject_invalid_source_timebase_or_provenance(self):
        reg, raw = inputs(FIRST)
        for value in [True, 0, -1, "2"]:
            with self.assertRaises(ValueError):
                select_lobby(reg, raw, value)
        with self.assertRaises(ValueError):
            select_lobby(reg, select_lobby(reg, raw, 1), 1)
        for key, value in [("scanned_until", 8500), ("fps", 60), ("frames", 765)]:
            reg, raw = inputs(FIRST)
            raw["games"]["A"][key] = value
            with self.assertRaises(ValueError):
                select_lobby(reg, raw, 1)
        reg, raw = inputs(FIRST)
        raw["games"]["A"]["candidates"][1]["frame"] = 100
        with self.assertRaises(ValueError):
            select_lobby(reg, raw, 1)
        raw["games"].clear()
        with self.assertRaises(ValueError):
            select_lobby(reg, raw, 1)
        with self.assertRaises(ValueError):
            select_lobby({"recordings": []}, raw, 1)

    def test_cli_reproduces_projection_and_reports_hash(self):
        reg, raw = inputs(f"{FIRST} {SECOND}")
        with tempfile.TemporaryDirectory() as root, redirect_stdout(StringIO()) as out:
            r, s, result = [Path(root) / name for name in ("reg", "scans", "out")]
            save(r, reg)
            save(s, raw)
            self.assertEqual(
                main(["select-lobby", str(r), str(s), str(result), "--number", "2"]), 0
            )
            self.assertEqual(read(result), select_lobby(reg, raw, 2))
            self.assertEqual(out.getvalue().strip(), sha(result))
