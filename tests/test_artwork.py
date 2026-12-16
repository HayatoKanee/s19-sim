import unittest
from base64 import b64decode
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from s19sim.artwork import portraits

# Tiny headers suffice for format detection. Browsers handle decoding in the viewer.
PNG = b"\x89PNG\r\n\x1a\n"
JPEG = b"\xff\xd8\xff"
WEBP = b"RIFF\x04\x00\x00\x00WEBP"


class ArtworkTest(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)

    def test_numeric_pack_preserves_keys_and_skips_unrelated_files(self):
        (self.folder / "3.JpG").write_bytes(JPEG)
        (self.folder / "0.webp").write_bytes(WEBP)
        (self.folder / "0.png").write_bytes(PNG)
        (self.folder / "5.svg").write_text("<svg></svg>")
        (self.folder / "other.png").write_bytes(b"not an image")
        (self.folder / "999.png").write_bytes(b"outside the roster")
        icons = portraits(self.folder)["icon"]
        self.assertEqual(set(icons), {0, 3})
        self.assertTrue(icons[3].startswith("data:image/jpeg;base64,"))
        self.assertEqual(b64decode(icons[0].split(",")[1]), PNG)

    def test_distinct_shop_and_board_packs(self):
        for part in ["icon", "shop"]:
            (self.folder / part).mkdir()
        (self.folder / "0.png").write_bytes(PNG)
        (self.folder / "shop/1.WebP").write_bytes(WEBP)
        (self.folder / "icon/1.jpeg").write_bytes(JPEG)
        result = portraits(self.folder)
        self.assertEqual(set(result["icon"]), {1})
        self.assertTrue(result["icon"][1].startswith("data:image/jpeg;"))
        self.assertTrue(result["shop"][1].startswith("data:image/webp;"))

    def test_alias_order_and_ambiguous_names(self):
        locale = self.folder / "en_US"
        locale.mkdir()
        roster = {
            "U0": {"name": "First"},
            "U1": {"name": "Second", "image": {"full": "Two.png"}},
            "U2": {"name": "Third", "image": {"full": "Three.png"}},
            "U3": {"name": "Fourth", "image": None},
            "U4": {"name": "Twin"},
            "U5": {"name": "TWIN"},
        }
        for stem in ["0", "First", "U0", "U1", "Two", "Three", "Third", "fourth", "Twin", "U5"]:
            (self.folder / f"{stem}.png").write_bytes(PNG + stem.encode())
        with (
            patch("s19sim.artwork.audit", return_value=tuple(roster)),
            patch("s19sim.artwork._load", return_value=roster),
        ):
            for data in [locale, self.folder]:
                icons = portraits(self.folder, data)["icon"]
                chosen = {k: b64decode(v.split(",")[1])[len(PNG) :] for k, v in icons.items()}
                self.assertEqual(chosen, {0: b"0", 1: b"U1", 2: b"Third", 3: b"fourth", 5: b"U5"})

    def test_flat_pack_routes_square_and_wide_images_separately(self):
        locale = self.folder / "zh_CN"
        locale.mkdir()
        roster = {
            "U0": {"name": "A", "image": {"icon": "Head.png", "full": "Splash.png"}},
            "U1": {"name": "B", "image": {"full": "WideOnly.png"}},
            "U2": {"name": "Two Words"},
        }
        for stem in ["Head", "Splash", "WideOnly", "twowords"]:
            (self.folder / f"{stem}.png").write_bytes(PNG + stem.encode())
        with (
            patch("s19sim.artwork.audit", return_value=tuple(roster)),
            patch("s19sim.artwork._load", return_value=roster),
        ):
            result = portraits(self.folder, self.folder)
        self.assertEqual(set(result["icon"]), {0, 2})
        self.assertEqual(set(result["shop"]), {0, 1})
        self.assertEqual(b64decode(result["icon"][0].split(",")[1]), PNG + b"Head")
        self.assertEqual(b64decode(result["shop"][0].split(",")[1]), PNG + b"Splash")

    def test_missing_folder_empty_pack_and_disguised_text(self):
        with self.assertRaisesRegex(ValueError, "portrait directory"):
            portraits(self.folder / "absent")
        with self.assertRaisesRegex(ValueError, "No matching portraits"):
            portraits(self.folder)
        (self.folder / "0.png").write_bytes(b"<html>")
        with self.assertRaisesRegex(ValueError, "PNG, JPEG or WebP"):
            portraits(self.folder)
