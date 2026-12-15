"""Name visible symbols from a versioned numeric reference bank. No artwork in the output."""

import re
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
from urllib.request import urlopen

from ..catalog import VERSION
from .sources import read, require, sha

ITEM_CATALOG = "eeb6f74abbc351b98201d764e8e3250a30154845596f447eb3f5cda292f7ae9b"
SCHEMA = 1
URL = "https://ddragon.leagueoflegends.com/cdn/" + VERSION + "/img/tft-item/"


def _projection():
    import numpy as np

    # Fixed random hyperplanes. Save only signs, never an image or a reversible resize.
    return np.random.default_rng(19103).standard_normal((12 * 12 * 3, 512), dtype=np.float32)


def _codes(patches, projection):
    import cv2 as cv
    import numpy as np

    values = []
    for a in patches:
        x = cv.resize(a, (12, 12), interpolation=cv.INTER_AREA).astype(np.float32)
        values.append((x - x.mean()).reshape(-1))
    return np.packbits(np.stack(values) @ projection > 0, axis=1)


def _fetch(pair, *, champion=False):
    import cv2 as cv
    import numpy as np

    key, filename = pair
    require(re.fullmatch(r"[A-Za-z0-9_.-]+[.]png", filename), "Unexpected reference filename")
    url = URL.replace("/tft-item/", "/tft-champion/") if champion else URL
    for _ in range(4):
        try:
            with urlopen(url + filename, timeout=12) as stream:
                buf = stream.read(2_000_000)
            if not buf.startswith(b"\x89PNG\r\n"):
                continue
            arr = cv.imdecode(np.frombuffer(buf, dtype=np.uint8), cv.IMREAD_COLOR)
            if arr is not None and min(arr.shape[:2]) >= 24:
                return key, sha256(buf).hexdigest(), arr
        except OSError:
            continue
    return key, None, None


def item_bank(catalog, out, workers=4):
    import cv2 as cv
    import numpy as np

    require(
        1 <= workers <= 12 and not out.exists(), "Expected fresh reference path and 1..12 workers"
    )
    cfg = read(catalog)
    require(sha(catalog) == ITEM_CATALOG and cfg["version"] == VERSION, "Wrong item catalog")
    cv.setNumThreads(1)
    rows = [(key, r["image"]["full"]) for key, r in sorted(cfg["data"].items())]
    projection = _projection()
    names = []
    hashes = []
    codes = []
    missing = []
    with ThreadPoolExecutor(max_workers=workers) as pool:
        for key, hash_value, image in pool.map(_fetch, rows):
            if image is None:
                missing.append(key)
                continue
            cells = []
            for size in (24, 26, 28, 30):
                a = cv.resize(image, (size, size), interpolation=cv.INTER_AREA)
                i = size // 2 - 10
                cells.append(a[i : i + 20, i : i + 20])
            names.append(key)
            hashes.append(hash_value)
            codes.append(_codes(cells, projection))
    require(len(names) >= 0.9 * len(rows), "Too few public references matched the declared catalog")
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("xb") as f:
        np.savez_compressed(
            f,
            version=VERSION,
            schema=SCHEMA,
            catalog=ITEM_CATALOG,
            names=names,
            hashes=hashes,
            codes=np.stack(codes),
            missing=np.array(missing, dtype=str),
        )
    return {"available": len(names), "missing": missing, "sha256": sha(out)}


class ItemReader:
    def __init__(self, path):
        import numpy as np

        with np.load(path, allow_pickle=False) as f:
            require(
                int(f["schema"]) == SCHEMA
                and str(f["catalog"]) == ITEM_CATALOG
                and str(f["version"]) == VERSION,
                "Unexpected reference bank",
            )
            self.names = f["names"].tolist()
            self.missing = f["missing"].tolist()
            self.codes = f["codes"]
        require(
            self.codes.shape == (len(self.names), 4, 64) and self.codes.dtype == np.uint8,
            "Corrupt item codes",
        )
        self.projection = _projection()
        self.bitcount = (
            np.unpackbits(np.arange(256, dtype=np.uint8)[:, None], axis=1)
            .sum(axis=1)
            .astype(np.uint8)
        )

    def scores(self, frame, x, y, slot):
        import numpy as np

        require(0 <= slot <= 2, "Invalid icon slot")
        x += 26 * slot - 8
        y += 14
        require(
            2 <= x <= frame.shape[1] - 22 and 2 <= y <= frame.shape[0] - 22, "Icon outside frame"
        )
        patches = [
            frame[y + dy : y + dy + 20, x + dx : x + dx + 20]
            for dy in range(-2, 3)
            for dx in range(-2, 3)
        ]
        codes = _codes(patches, self.projection)
        errors = self.bitcount[np.bitwise_xor(codes[:, None, None, :], self.codes[None, :, :, :])]
        return 1 - errors.sum(axis=3).min(axis=(0, 2)) / 512

    def identify(self, views):
        import numpy as np

        if len(views) < 2:
            return {"id": None, "candidates": [], "views": len(views)}
        scores = np.median(np.stack(views), axis=0)
        ranks = np.argsort(-scores, kind="stable")[:3]
        a, b = ranks[:2]
        confident = (
            scores[a] >= 0.75
            and scores[a] - scores[b] >= 0.06
            and sum(v.argmax() == a for v in views) >= 2
        )
        return {
            "id": self.names[a] if confident else None,
            "views": len(views),
            "candidates": [[self.names[j], round(float(scores[j]), 4)] for j in ranks],
        }
