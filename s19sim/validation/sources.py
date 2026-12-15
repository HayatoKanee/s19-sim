"""Collect declared YouTube videos and keep local provenance without download URLs."""

import hashlib
import json
import re
import subprocess
from datetime import UTC, datetime
from pathlib import Path

from ..baseline import PATCH

VIDEO_ID = re.compile(r"[A-Za-z0-9_-]{11}")
TAG = re.compile(r"(?<![0-9.])19\.1\s*C(?![a-z0-9])", re.IGNORECASE)
OTHER = re.compile(r"(?<![0-9.])19\.1\s*[ABD-Z](?![a-z0-9])|(?<!#)\bPBE\b", re.IGNORECASE)


def utc():
    return datetime.now(UTC).isoformat(timespec="seconds")


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def load(path):
    return Path(path).read_text(encoding="utf-8-sig")


def read(path):
    return json.loads(load(path))


def encoded(value):
    return json.dumps(
        value, ensure_ascii=False, allow_nan=False, sort_keys=True, separators=(",", ":")
    ).encode()


def digest(value):
    return hashlib.sha256(encoded(value)).hexdigest()


def sha(path):
    with Path(path).open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def save(path, value):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("x", encoding="utf-8") as f:
        f.write(json.dumps(value, ensure_ascii=False, indent=2, allow_nan=False) + "\n")


def metadata(doc, video_id):
    require(bool(VIDEO_ID.fullmatch(video_id)) and doc.get("id") == video_id, "Mismatched video ID")
    require(doc.get("live_status") in ("not_live", "was_live"), "Expected a recorded game")
    title = doc["title"]
    description = doc.get("description") or ""
    mention = next((s for s in [title, *description.splitlines()] if TAG.search(s)), None)
    require(
        mention is not None
        and not OTHER.search(title + "\n" + description)
        and not re.search(r"\bPBE\b", title + "\n" + mention, re.IGNORECASE),
        "Missing or conflicting explicit patch evidence",
    )
    match = TAG.search(mention)
    return {
        "game": video_id,
        "channel": doc["channel"],
        "channel_id": doc["channel_id"],
        "url": f"https://www.youtube.com/watch?v={video_id}",
        "date": doc["upload_date"],
        "duration": doc["duration"],
        "patch": PATCH,
        "tag_source": "title" if mention == title else "description",
        "pbe_hashtag": bool(re.search(r"#pbe\b", description, re.IGNORECASE)),
        "tag": match.group(0),
        "metadata_sha256": digest(doc),
    }


def fetch(ids, folder, yt="yt-dlp", ffmpeg=None):
    """Store the creator metadata separately from the video. Skip unqualified sources."""
    folder = Path(folder).resolve()
    folder.mkdir(parents=True, exist_ok=True)
    require(
        len(set(ids)) == len(ids) and all(VIDEO_ID.fullmatch(i) for i in ids),
        "Provide distinct YouTube video IDs",
    )
    base = [
        yt,
        "--ignore-config",
        "--no-playlist",
        "--no-overwrites",
        "--no-progress",
        "--quiet",
        "--js-runtimes",
        "node",
        "--abort-on-unavailable-fragments",
        "--retries",
        "5",
    ]
    if ffmpeg:
        base.extend(["--ffmpeg-location", str(ffmpeg)])
    result = []
    for i in ids:
        url = f"https://www.youtube.com/watch?v={i}"
        info = folder / f"{i}.json"
        try:
            if info.exists():
                doc = read(info)
            else:
                out = subprocess.run(
                    [*base, "--skip-download", "--dump-single-json", url],
                    check=True,
                    capture_output=True,
                )
                raw = json.loads(out.stdout)
                doc = {
                    k: raw.get(k)
                    for k in (
                        "id",
                        "channel",
                        "channel_id",
                        "upload_date",
                        "duration",
                        "title",
                        "description",
                        "live_status",
                        "fps",
                        "width",
                        "height",
                    )
                }
                save(info, doc)
            metadata(doc, i)
            path = folder / f"TFT-{PATCH}-{i}.mp4"
            if not path.is_file():
                subprocess.run(
                    [
                        *base,
                        "--continue",
                        "--merge-output-format",
                        "mp4",
                        "-f",
                        "bv[height=1080][vcodec^=avc1]+ba[ext=m4a]",
                        "-P",
                        str(folder),
                        "-o",
                        f"TFT-{PATCH}-%(id)s.%(ext)s",
                        url,
                    ],
                    check=True,
                )
            require(path.is_file(), "Video missing after download")
            result.append({"id": i, "path": str(path), "metadata": str(info)})
        except (ValueError, subprocess.CalledProcessError) as exc:
            result.append({"id": i, "error": str(exc)})
    return result


def _inspect(path):
    from .capture import video

    with video(path) as (_, fps, frames):
        return {
            "path": str(path),
            "bytes": path.stat().st_size,
            "fps": fps,
            "frames": frames,
            "seconds": round(frames / fps, 3),
            "sha256": sha(path),
        }


def register(config, root):
    """Require a separate donor recording for HUD templates and reject byte duplicates."""
    ref = config["reference"]
    require(bool(VIDEO_ID.fullmatch(ref["id"])), "Invalid development ID")
    source = _inspect((root / ref["path"]).resolve())
    excluded = set(config.get("development", [])) | {ref["id"]}
    seen = set(excluded)
    hashes = {source["sha256"]}
    recordings = []
    for item in config["sources"]:
        i = item["id"]
        require(i not in seen, "Repeated ID or development game in holdout")
        path = (root / item["path"]).resolve()
        raw = read(root / item["metadata"])
        row = metadata(raw, i)
        row.update(_inspect(path))
        require(row["sha256"] not in hashes, "Duplicate recording")
        require(abs(row["seconds"] - row["duration"]) <= 1.5, "Unexpected recording duration")
        row.update(split="holdout")
        seen.add(i)
        hashes.add(row["sha256"])
        recordings.append(row)
    require(recordings, "No holdout games")
    return {
        "registered": utc(),
        "patch": PATCH,
        "development": sorted(excluded),
        "reference": {**ref, **source},
        "recordings": recordings,
    }


def verify_files(registry):
    for row in [registry["reference"], *registry["recordings"]]:
        require(sha(row["path"]) == row["sha256"], "Recording changed after registration")


def eligible(candidate):
    """Legacy prefix scans used the countdown slope only."""
    if "combat_clock" in candidate:
        return candidate["combat_clock"] is True
    return candidate["setup_steps"] >= 2
