import io
import json
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

from s19sim import ACTIONS, INDEX, PROFILE
from s19sim.__main__ import main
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

    def test_audit_does_not_need_a_run_profile(self):
        output = io.StringIO()
        with (
            patch("sys.argv", ["s19sim", "audit", "example"]),
            patch("s19sim.__main__.audit", return_value=tuple(range(94))),
            redirect_stdout(output),
        ):
            main()
        self.assertEqual(
            json.loads(output.getvalue()), {"profile": PROFILE, "units": 94, "gated": 36}
        )

    def test_refuse_changed_catalog(self):
        with tempfile.TemporaryDirectory() as path:
            folder = Path(path)
            for version, message in (("0", "version"), (VERSION, "roster mismatch")):
                doc = {"version": version, "type": "tft-champion", "data": {}}
                (folder / "tft-champion.json").write_text(json.dumps(doc), encoding="utf-8")
                with self.assertRaisesRegex(ValueError, message):
                    audit(folder)
