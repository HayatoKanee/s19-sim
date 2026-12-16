"""Distinguish a combat clock from the planning and overtime resets."""

from pathlib import Path

from .capture import classify, sample, video


def _clock(im):
    import cv2 as cv

    return cv.cvtColor(im[5:30, 1105:1177], cv.COLOR_BGR2GRAY)


def _digits(im, compact):
    # In a compact HUD the icon and the time digits scale independently.
    cols = slice(29, 56) if compact else slice(9, -15)
    return _clock(im)[2:-2, cols]


def clocks(recording, frames, *, compact=False):
    with video(recording) as (cap, _, _):
        return {t: _digits(next(sample(cap, f, f + 1))[1], compact) for t, f in frames.items()}


def qualify(src, rows, templates, digits, *, compact=False):
    import cv2 as cv

    cv.setNumThreads(1)

    with video(Path(src["path"])) as (cap, rate, size):
        for r in rows:
            r["combat_clock"] = False
            f = r["frame"]
            if f < round(1.6 * rate) or f + rate >= size:
                continue
            before, after = [], []
            start = f - round(0.8 * rate)
            for n, im in sample(cap, start, f + round(0.65 * rate), rate / 5):
                if n < f - round(0.2 * rate):
                    before.append(
                        classify(
                            cv.cvtColor(im[2:34, 748:827], cv.COLOR_BGR2GRAY),
                            templates,
                            compact=compact,
                        )
                    )
                elif n > f:
                    after.append(classify(_clock(im), digits, compact=compact))
            if not before or not after:
                continue
            matches = [v for label, v, _ in before if label == r["round"]]
            r["prior_match"] = max(matches, default=0)
            r["reset_match"] = max(v for _, v, _ in after)
            r["prior_guess"] = max(before, key=lambda x: x[1])[0]
            r["clock"] = max(after, key=lambda x: x[1])[0]
            r["combat_clock"] = r["prior_match"] >= 0.89 and r["reset_match"] >= 0.80
            if compact:
                # A smaller template is easier to match by accident, so corroborate it.
                r["countdown_reads"] = sum(t == "30" and score >= 0.80 for t, score, _ in after)
                r["combat_clock"] = (
                    r["combat_clock"]
                    and r["setup_steps"] >= 2
                    and r["countdown_reads"] >= 2
                    and r["prior_guess"] == r["round"]
                )
