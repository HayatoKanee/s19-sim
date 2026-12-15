"""Find recurring visible symbols for review without retaining any image templates."""

from pathlib import Path

from .inventory import _batch
from .sources import digest, read, require, verify_files

# Small registration errors are common after compression and bar movement.
OFFSETS = ((0, 0), (-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1))
MIN_SIMILARITY = 0.88


def _features(image, x, y, slot):
    import cv2 as cv
    import numpy as np

    x += 26 * slot - 8
    y += 14
    require(1 <= x <= image.shape[1] - 21 and 1 <= y <= image.shape[0] - 21, "Symbol outside frame")
    vectors = []
    for dx, dy in OFFSETS:
        patch = image[y + dy : y + dy + 20, x + dx : x + dx + 20]
        v = cv.resize(patch, (10, 10), interpolation=cv.INTER_AREA).astype(np.float32).reshape(-1)
        v -= v.mean()
        vectors.append(v / max(float(np.linalg.norm(v)), 1.0))
    return np.stack(vectors)


def _worker(job):
    import cv2 as cv
    import numpy as np

    from .capture import sample, video

    src, windows = job
    cv.setNumThreads(1)
    records = []
    with video(Path(src["path"])) as (cap, fps, size):
        require(abs(fps - src["fps"]) < 0.001 and size == src["frames"], "Source metadata changed")
        for w in windows:
            start = w["frame"]
            symbols = {}
            for a in w["opening"]:
                count = a["visible_icons"]
                if not count:
                    continue
                require(type(count) is int and 1 <= count <= 3, "Invalid icon count")
                for slot in range(count):
                    symbols[a["anchor"], slot] = []
            if not symbols:
                continue
            for n, (_, image) in enumerate(
                sample(cap, start - round(4 * fps / 10), start + 1, fps / 10, offset=4)
            ):
                for a in w["opening"]:
                    count = a["visible_icons"]
                    if not count or a["counts"][n] != count:
                        continue
                    loc = a["positions"][n]
                    require(loc is not None, "Missing icon coordinates")
                    for slot in range(count):
                        symbols[a["anchor"], slot].append(_features(image, *loc, slot))
            for (anchor, slot), views in symbols.items():
                require(len(views) >= 2, "Unconfirmed slot")
                features = np.mean(views[-3:], axis=0)
                features /= np.maximum(np.linalg.norm(features, axis=1, keepdims=True), 1e-6)
                item = {
                    "game": src["game"],
                    "round": w["round"],
                    "frame": start,
                    "anchor": anchor,
                    "slot": slot,
                }
                records.append((item, features))
    return records


def _groups(similarities, threshold=MIN_SIMILARITY):
    """Each member must match the representative directly. No transitive chaining."""
    import numpy as np

    n = len(similarities)
    if n == 0:
        return []
    links = similarities >= threshold
    np.fill_diagonal(links, True)
    available = np.ones(n, dtype=bool)
    sizes = links.sum(axis=1)
    result = []
    while available.any():
        leader = int(np.argmax(np.where(available, sizes, -1)))
        group = links[leader] & available
        others = np.flatnonzero(group).tolist()
        others.remove(leader)
        result.append([leader, *others])
        available[group] = False
        sizes -= links[:, group].sum(axis=1)
    return result


def group_icons(registry, folder, icons, workers=1):
    import numpy as np

    index = read(folder / "index.json")
    require(
        workers >= 1
        and index["registry_sha256"] == digest(registry)
        and icons["inventory_sha256"] == digest(index),
        "Unrelated icon results",
    )
    require(
        [(w["game"], w["frame"], w["round"]) for w in icons["windows"]]
        == [(w["game"], w["frame"], w["round"]) for w in index["windows"]],
        "Unexpected icon window order",
    )
    verify_files(registry)
    jobs = [
        (src, [w for w in icons["windows"] if w["game"] == src["game"]])
        for src in registry["recordings"]
    ]
    symbols = [s for group in _batch(_worker, jobs, workers) for s in group]
    out = {
        "status": "unreviewed",
        "icons_sha256": digest(icons),
        "threshold": MIN_SIMILARITY,
        "groups": [],
    }
    if not symbols:
        return out
    feats = np.stack([f for _, f in symbols])
    # Each orientation has to pass. Intermediate color descriptors stay in memory.
    scores = np.full((len(symbols), len(symbols)), -1, dtype=np.float32)
    for j in range(len(OFFSETS)):
        np.maximum(scores, feats[:, 0] @ feats[:, j].T, out=scores)
    scores = np.minimum(scores, scores.T)
    for group_id, group in enumerate(_groups(scores), 1):
        out["groups"].append(
            {
                "id": group_id,
                "members": [
                    {**symbols[i][0], "similarity": round(float(scores[group[0], i]), 4)}
                    for i in group
                ],
            }
        )
    return out
