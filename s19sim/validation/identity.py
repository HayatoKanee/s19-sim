"""Opening-only visual retrieval from labelled development recordings."""

import json
from pathlib import Path

from ..probe import _board
from ..stats import TABLE
from ..tracking import GRID, Anchor, _bind
from .sources import require, sha

ENCODER = "83141175ec78b4ff9a2bb58a4c7c264ba0054d1c2e122e5a8114b79a8d4179ea"
SCHEMA = 2
DIM = 3 * 384


def mana_width(key):
    row = TABLE[key]
    return 63 * row.start / max(1, row.cap)


def centre(side, cell):
    x, dx, y = GRID[1 if side == "left" else -1][cell // 7]
    return x + dx * (cell % 7), y


def parts(model, images):
    import cv2 as cv
    import numpy as np
    import onnxruntime as ort

    require(sha(model) == ENCODER, "Unexpected visual encoder")
    options = ort.SessionOptions()
    options.intra_op_num_threads = 4
    options.inter_op_num_threads = 1
    session = ort.InferenceSession(
        str(model), sess_options=options, providers=["CPUExecutionProvider"]
    )
    out = []
    for j in range(0, len(images), 12):
        rgb = (
            np.stack(
                [
                    cv.resize(a, (224, 224), interpolation=cv.INTER_CUBIC)[:, :, ::-1]
                    for a in images[j : j + 12]
                ]
            ).astype(np.float32)
            / 255
        )
        values = (rgb - np.float32([0.485, 0.456, 0.406])) / np.float32([0.229, 0.224, 0.225])
        tokens = session.run(["last_hidden_state"], {"pixel_values": values.transpose(0, 3, 1, 2)})[
            0
        ]
        fields = tokens[:, 1:].reshape(-1, 16, 16, 384)
        core = fields[:, 2:12, 4:12].mean(axis=(1, 2))
        upper = fields[:, 1:8, 5:11].mean(axis=(1, 2))
        avg = fields.mean(axis=(1, 2))
        f = np.stack([tokens[:, 0], core, upper, core - avg], axis=1)
        out.append(f / np.maximum(np.linalg.norm(f, axis=2, keepdims=True), 1e-8))
    return np.concatenate(out) if out else np.empty((0, 4, 384), dtype=np.float32)


def combine(values):
    """Combine overall, torso and upper-body similarities in a 1:1:2 ratio."""
    import numpy as np

    return np.concatenate(
        [
            values[..., 0, :] * 0.5,
            values[..., 1, :] * 0.5,
            values[..., 2, :] * np.sqrt(np.float32(0.5)),
        ],
        axis=-1,
    )


def encode(model, images):
    return combine(parts(model, images))


def training_examples(game, opening, metadata, features, zero):
    """Accept only unambiguous labelled assignments consistent with the visible initial bar."""
    units = [
        (sign, piece)
        for sign, side in [(1, "left"), (-1, "right")]
        for piece in _board(opening[side])
    ]
    anchors = [
        Anchor(x, y, stars, mana, n, q, last)
        for x, y, stars, mana, scale, q, n, first, last in metadata
    ]
    require(len(anchors) == len(features), "Inconsistent feature rows")
    for index, j in _bind(units, anchors, zero).items():
        sign, piece = units[index]
        a = anchors[j]
        if a.support < 5 or abs(mana_width(piece.key) - a.mana) > 5:
            continue
        side = "left" if sign > 0 else "right"
        _, y = centre(side, piece.cell)
        yield (
            {
                "game": game,
                "key": piece.key,
                "side": side,
                "row": piece.cell // 7,
                "dy": a.y - y,
                "mana": a.mana,
            },
            features[j],
        )


def save_gallery(path, examples, sources):
    import numpy as np

    require(examples and sources, "No verified development examples")
    rows, features = zip(*examples, strict=True)
    _validate_rows(rows, sources)
    vectors = np.array(features, dtype=np.float32)
    require(
        vectors.shape == (len(rows), 2, DIM) and np.isfinite(vectors).all(),
        "Invalid development vectors",
    )
    doc = {"schema": SCHEMA, "encoder": ENCODER, "sources": sources, "rows": rows}
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("xb") as f:
        np.savez_compressed(f, meta=json.dumps(doc, sort_keys=True), features=vectors)


def select_cell(anchor, height=0):
    """Horizontal position determines column. Keep genuinely ambiguous depths unresolved."""
    cells = []
    for cell in anchor["cells"]:
        x, y = centre(anchor["side"], cell)
        dx = abs(x - anchor["x"])
        dy = abs(y + height - anchor["y"])
        if dx <= 42 and dy <= 55:
            cells.append(((dx / 19) ** 2 + (dy / 29) ** 2, cell))
    cells.sort()
    if not cells or len(cells) > 1 and cells[1][0] - cells[0][0] < 0.5:
        return None
    return cells[0][1]


def camera_views(frames, anchor, zero):
    """Use two pre-reset views, excluding the opening bar and most of the slots."""
    x, y = anchor["x"], anchor["y"]
    if x < 22 or y < 0 or x + 86 > frames[0].shape[1] or y + 132 > frames[0].shape[0]:
        return []
    ticks = [max(0, zero - min(14, anchor["support"]) + 1), zero - 4]
    if anchor.get("late_anchor"):
        ticks = [zero - 2, zero]
    return [frames[t][y + 26 : y + 132, x - 22 : x + 86] for t in ticks]


def _validate_rows(rows, sources):
    require(
        isinstance(sources, dict)
        and sources
        and all(
            isinstance(k, str)
            and k
            and isinstance(v, str)
            and len(v) == 64
            and all(ch in "0123456789abcdef" for ch in v)
            for k, v in sources.items()
        )
        and len(set(sources.values())) == len(sources),
        "Invalid development video hashes",
    )
    require(
        rows
        and all(
            row["game"] in sources
            and type(row["key"]) is int
            and row["key"] in range(len(TABLE))
            and row["side"] in ("left", "right")
            and type(row["row"]) is int
            and row["row"] in range(4)
            and type(row["dy"]) in (int, float)
            and abs(row["dy"]) < 1080
            for row in rows
        ),
        "Invalid reference labels",
    )


class Gallery:
    def __init__(self, path):
        import numpy as np

        with np.load(Path(path), allow_pickle=False) as f:
            meta = json.loads(str(f["meta"]))
            self.features = f["features"]
        require(meta["schema"] == SCHEMA and meta["encoder"] == ENCODER, "Gallery encoder mismatch")
        self.sources = meta["sources"]
        self.rows = meta["rows"]
        _validate_rows(self.rows, self.sources)
        require(
            self.rows
            and self.features.shape == (len(self.rows), 2, DIM)
            and np.isfinite(self.features).all(),
            "Damaged visual references",
        )

    def check_split(self, registry):
        for src in registry["recordings"]:
            require(
                src["game"] not in self.sources and src["sha256"] not in self.sources.values(),
                "Development source in recognition holdout",
            )

    def identify(self, anchor, views, exclude=None, *, front_prior=False):
        import numpy as np

        if not len(views):
            return {"key": None, "cell": select_cell(anchor), "candidates": []}
        sim = (self.features @ views.T).max(axis=(1, 2))
        ranked = {}
        cell = select_cell(anchor)
        for i, sample in enumerate(self.rows):
            if sample["game"] == exclude:
                continue
            key = sample["key"]
            gap = abs(anchor["mana"] - mana_width(key))
            score = float(sim[i]) - min(0.23, max(0, gap - 3) * 0.019)
            if cell is not None and abs(sample["row"] - cell // 7) > 1:
                score -= 0.035
            # Optional sensitivity analysis. Never forbid unconventional positions.
            if front_prior and cell is not None and cell < 7 and TABLE[key].reach >= 4:
                score -= 0.025
            if key not in ranked or ranked[key][0] < score:
                ranked[key] = (score, float(sim[i]), gap)
        order = sorted(ranked, key=lambda k: (-ranked[k][0], k))[:3]
        chosen = None
        height = 0
        if len(order) >= 2:
            best, other = order[:2]
            margin = ranked[best][0] - ranked[other][0]
            if ranked[best][1] >= 0.61 and ranked[best][2] <= 5 and margin >= 0.04:
                chosen = best
                deltas = [
                    v["dy"]
                    for v in self.rows
                    if v["key"] == best and v["game"] != exclude and v["side"] == anchor["side"]
                ]
                if deltas:
                    height = float(np.median(deltas))
        return {
            "key": chosen,
            "cell": select_cell(anchor, height),
            "candidates": [
                {
                    "key": k,
                    "score": round(ranked[k][0], 4),
                    "cosine": round(ranked[k][1], 4),
                    "mana_gap_px": round(ranked[k][2], 2),
                }
                for k in order
            ],
        }
