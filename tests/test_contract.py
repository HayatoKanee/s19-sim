import json
import tempfile
import unittest
from pathlib import Path

from s19sim import ACTIONS, INDEX
from s19sim.catalog import VERSION, audit
from s19sim.episodes import play
from s19sim.policies import baseline


class ContractTest(unittest.TestCase):
    def test_action_ids_are_unique(self):
        self.assertEqual(len(ACTIONS), 137)
        self.assertEqual([INDEX[a] for a in ACTIONS], list(range(len(ACTIONS))))

    def test_default_profile_regression(self):
        result = play(19, [baseline] * 8, check=True)
        self.assertEqual(result.placements, (2, 7, 6, 8, 4, 5, 1, 3))
        self.assertEqual((result.decisions, result.rounds, result.capped), (992, 35, 0))

    def test_refuse_changed_catalog(self):
        with tempfile.TemporaryDirectory() as path:
            folder = Path(path)
            for version, message in (("0", "version"), (VERSION, "roster mismatch")):
                doc = {"version": version, "type": "tft-champion", "data": {}}
                (folder / "tft-champion.json").write_text(json.dumps(doc), encoding="utf-8")
                with self.assertRaisesRegex(ValueError, message):
                    audit(folder)
