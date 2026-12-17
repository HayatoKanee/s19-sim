# Blind evaluation of recorded fights

> **Historical study.** These measurements and command examples refer to the [earlier implementation](https://github.com/HayatoKanee/tft-s19-sim/tree/91968508268f31e6c3874d7337df82d14a74c3c1). See the [Rust guide](rust.md) and [current validation report](status-19.1c.md) for this checkout.

Use `python -m s19sim.validation` from the project root. The offline commands separate the starting board, the prediction archive, the video measurements and the final labels. Keep local recordings and generated outputs under ignored paths. The Python dependencies are available with `python -m pip install -e ".[vision]"`. Fetching also needs yt-dlp, Node and FFmpeg on PATH, or the executable paths through `--yt-dlp` and `--ffmpeg`. Scoring an archived run only needs the standard library and the package.

For a stage-by-stage audit or an independent check using recorded survivors and player HP, see [mid and late game validation](stages.md).

## 1. Choose the games before inspecting outcomes

Prefer one full game per file and distinct uploaders. For a compilation, select one [observed lobby](#long-recordings) per file. Check for edits, reposts, common lobbies, speed changes and obscured HUDs. Record any known overlap. Register *all* videos used for rule changes or template calibration in the development list. An upload date or a generic 19.1 tag is insufficient. A creator's explicit 19.1C tag supports inclusion but cannot prove a server build. The reader rejects conflicting lettered patches and PBE declarations. Separate generic `#pbe` hashtags trigger an additional sensitivity analysis.

For permitted recordings, use the video IDs as arguments. This command prints an array for the `sources` field. Check its exit status and any per-ID errors before proceeding. It stores reduced metadata without stream URLs.

```powershell
python -m s19sim.validation fetch local/videos yNDaIN6ncIc _ph_s5ufCRc NC7U_a9XDk0 ICCgJcBB9Sc bj7z0FI-rY0
```

These IDs identify the first evaluation cohort. Once results have been inspected or used for tuning, use fresh games for a new confirmatory comparison.

Create `local/config.json`. Paths are absolute or relative to the config file. This short example targets round 2-1. The donor coordinates belong to the 1920×1080, 60 fps copy of XKVncSFquRs. For a different donor, set each stage and countdown value to a zero-based frame showing it clearly. Each badge is a frame number followed by the x and y coordinates of the start of a visible health bar. The reader derives templates from that donor in memory.

```json
{
  "reference": {
    "id": "XKVncSFquRs",
    "path": "videos/donor.mp4",
    "stages": {"2-1": 5590},
    "clock_frames": {"30": 5697, "29": 5754, "28": 5815},
    "badges": [[5580, 539, 593], [5580, 669, 589]]
  },
  "development": ["RzpayYmKv7Q", "DL-G1oYvEd8"],
  "sources": [
    {"id": "yNDaIN6ncIc", "path": "videos/TFT-19.1C-yNDaIN6ncIc.mp4", "metadata": "videos/yNDaIN6ncIc.json"}
  ]
}
```

`register` records source hashes, frame rates, lengths and version evidence. Duplicate IDs, byte-identical files, donor overlap and duration discrepancies over 1.5 s stop the run. Re-encoded duplicates still require review. Prefer constant frame rate recordings with an unobstructed standard HUD. Validate the file with FFmpeg if a download was interrupted.

## 2. Scan the HUD and review only the opening

```powershell
python -m s19sim.validation register local/config.json local/sources.json
python -m s19sim.validation scan local/sources.json local/scans.json --workers 4
python -m s19sim.validation draft local/sources.json local/scans.json local/plan.json --rounds 2-1
```

The scanner samples the clock at 5 Hz and refines resets to a source frame. With `clock_frames` it requires a matching pre-reset stage and a 28–30 s combat countdown. Omitting that field preserves the original countdown-slope filter for archived protocols. Use `--seconds 540` to scan a prefix only. To include later fights supply stage frames for each desired PvP round and pass the round list to `draft`. Missing and ambiguous starts appear as exclusions. Every declared game and round must have an opening or an explanation.

Resolve each opening row as `[unit key, stars, starting cell]` in [board coordinates](combat.md#isolated-fights). Review both sides, duplicated or missing cells, stars, equipment and identities from pre-fight frames. The tool leaves unknown IDs and ambiguous cells null. Record unsupported or uncertain inputs in `limitations`. When the board is unreadable, move its game and round into `excluded` with a reason before forecasting. Never tune a starting board to its outcome.

### Compact timer digits

For uploads with a smaller timer font, use `python -m s19sim.validation scan local/sources.json local/compact.json --compact-clock --workers 3`. This opt-in profile matches the digits without the adjacent icon and adds an 86% template scale. Include a `"30"` entry in the donor's `clock_frames`. The reader requires a matching prior stage at 0.89 or higher, at least two fast setup steps and two readings of 30 at 0.80 or higher. The smaller crop can miss a start with a clipped countdown. Use the same scan throughout a study and record the profile before inspecting outcomes.

### Long recordings

Choose a lobby number before looking at the outcomes. A multi-game upload still represents one source. Use a complete scan with `clock_frames` and stage templates covering stage 2, stage 4 and all later target rounds. Retain the raw scan.

```powershell
python -m s19sim.validation select-lobby local/sources.json local/scans.json local/second.json --number 2
python -m s19sim.validation draft local/sources.json local/second.json local/second-plan.json --rounds 3-1 4-1
```

Use `second.json` as the scan for identification, freezing and measurement, keeping the same registry. The derived file records the raw scan digest, selected number and original frame indices. It considers only confirmed combat clocks. Each observed lobby through the selected one needs at least two distinct stage 2 rounds, in order, before a later stage. A transition from stage 4 or later back to stage 2 starts a new lobby. Other backwards transitions exclude that upload. Repeated labels within a lobby are dropped with an ambiguity notice. Missing lobbies stay in the denominator. A scan cannot detect an entirely omitted game, so also check for edits and repeated footage.

Each review sheet can include a `reappeared` flag next to a suggested end bar. It means that a stable extra bar disappeared briefly and was found in the same area again, with other bars still in place. Check the recording for a summon, overlap or a camera change before assigning cells. An empty or incomplete list can still occur. The reader cannot identify which survivors contribute to player damage.

## 3. Pin predictions before reading results

```powershell
$seal = python -m s19sim.validation freeze local/sources.json local/scans.json local/plan.json local/frozen --workers 3 --seeds 1000 --trace-seeds 100
python -m s19sim.validation verify local/frozen --seal $seal
python -m s19sim.validation measure local/frozen local/scans.json local/capture --seal $seal --workers 3
python -m s19sim.validation review local/capture/measured.json local/review.json
```

The default `--comparison timing` pairs the two original timing studies. Add `--comparison season` to the `freeze` command for a direct `client` versus `season` comparison. Give each comparison a fresh output directory and keep its own seal. Both runs of one pair use identical opening records and seed ranges. The optional [observed season fields](season-trial.md#recorded-openings) affect only the season model. The archived model names determine the columns in scoring, stage summaries and timing checks. A repeat on previously read games is a retrospective check.

Store the printed 64-character digest separately. Keep the forecast files away from the reviewer until labels are locked. Each study stores all numerical outcomes and a deterministic trace prefix. The seal binds those files to the protocol, code hashes, source registry, scan and opening plan. This detects edits against a retained digest. It cannot enforce human blinding or provide an independent timestamp.

The meter reader samples at 10 Hz from 1.6 s before the opening for up to 45 s after it. `--include-extra` also archives unscored windows from that scan. Gzip JSON includes a column list, source frame, rate, zero index and per-tick bars. HP and mana fields are bar widths in pixels. Negative stars identify the opposing side. Occlusion, shields, camera changes, summons and cuts can all affect visibility.

## 4. Review independently and score

Edit only the review sheet. Keep the source-derived candidate and bars intact.

- Set `signed` to player damage, positive for a left win, negative for a right win, zero for a draw. Leave it null when unclear.
- Check the proposed one-sided finish against the recording and set `accept_endpoint` only if supported. Otherwise provide `through_ms` for the last usable meter sample, measured from the opening.
- Supply `cells_by_x` in the order of stable visible bars from left to right, using each survivor's *starting* cell. Leave it empty if identities are uncertain. Add a timestamped explanation in `evidence` for every case.
- Preserve the reviewed sheet and its digest. For stronger separation, have a second reviewer work without access to the predictions.

```powershell
python -m s19sim.validation score local/frozen local/capture/measured.json local/review.json local/scores --seal $seal
```

Scoring writes `local/scores.approved.json`, per-case series and `local/scores/results.json`. It reads the pinned predictions without re-running the model. Use a fresh output directory for each score. A strict majority determines the winning side. The mode determines the signed damage prediction. The Brier and CRPS scores also assess probabilities. Lower error scores are better.

HP and mana errors use common timestamps with at least 80% of trace seeds available in both studies. Errors are averaged within game and then across games. A confirmed end time allows ±250 ms. Stable HP estimates from a 63-pixel bar allow ±3 percentage points. Joint timed hits require the full survivor set, all measured survivor HP intervals and time in a single seed. A complete match also requires correct side and signed damage. Report eligible observations and independent game counts separately. Missing observations do not imply zero HP.

### Check rapid changes at the original frame rate

Use the frozen openings to check the first ten seconds without using the winner, actor
labels or forecast values. The command verifies the study seal, hashes the source videos
again and checks that the frame before each registered opening precedes the clock reset.

```powershell
python -m s19sim.validation frame-events local/frozen local/frame-events.json --seal $seal
```

Use `--seconds` for a window of 1 to 45 seconds. Review cuts before using a longer
window. Each event includes the source frame, bounding times relative to the timer reset,
coordinates, side, stars, badge quality and four consecutive HUD widths in pixels. The
first two widths precede the change. The last two follow it. The reader requires a
locally unambiguous match across all four frames. It skips occluded meters and gaps.

The 1080p detector flags a visible near-full to near-empty mana change at 49 or more
pixels down to 12 or fewer. It also reports sustained gains of at least 6 mana-bar
pixels and losses of at least 3 health-bar pixels. These are image analysis thresholds.
They do not specify in-game quantities. Bar movement, a blocked view, gradual changes
and edits can hide events. A reset is a timing proxy. Separately verify the actor and
check for simultaneous changes before attributing an ability or targeting error.
Keep the original observations and report any finer timing analysis separately.

## 5. Export unreviewed windows separately

After the blind evaluation, use a full scan with the relevant stage templates. Both commands below must use the same registry and scan.

```powershell
python -m s19sim.validation inventory local/sources.json local/scans.json local/full --workers 4
python -m s19sim.validation export local/sources.json local/scans.json local/full local/windows.csv --bars local/bars.csv.gz
```

Rerun the same inventory command after an interruption. Source, scan and reader fingerprints must match. Completed windows are hash-checked, decompressed and checked for frame count before reuse. Incomplete streams are regenerated. A completed index is checked against every archive, and any mismatch stops the run. Use a fresh directory for different inputs or a damaged completed inventory. The CSV links to opening and suggested ending timestamps. Its windows may include post-fight footage. They are review candidates only. Avoid pooling them as independent games or using unconfirmed endpoints as training labels.

The optional `--bars` path receives gzip CSV with one row per detected bar from the opening onward. Join on `video_id` and `start_frame`. The source frame and elapsed milliseconds are included. The detector reports pixel positions, signed stars, HP and mana widths, quality and scale. Flag bits 1, 2, 4 and 8 denote overlay, obscured HP, obscured mana and weak badge. A bar is a detection with no persistent unit ID. Use the JSON windows for pre-roll and empty sample times.


## 6. Diagnose input gaps and timing after scoring

These checks reuse a completed inventory and the frozen numeric forecasts. They are exploratory. Keep the original protocol, measurements and score unchanged. The commands use a new output file on every run.

```powershell
python -m s19sim.validation icons local/sources.json local/scans.json local/full local/icons.json --workers 4
python -m s19sim.validation group-icons local/sources.json local/full local/icons.json local/groups.json --workers 4
python -m s19sim.validation events local/sources.json local/scans.json local/full local/events.json
python -m s19sim.validation timing-check local/frozen local/capture/measured.json local/scores.approved.json local/timing.json --seal $seal
```

Use a separate registry and scan for the full inventory if the blind evaluation was limited to a prefix. The icon commands need the recordings and the vision extra. The events and timing commands work from the numerical files offline.

### What a visible slot means

The detector checks five samples from 400 ms before the clock reset through the reset frame. Each bar must match at most one anchored position at the same rank and on the same side. For the standard 1080p HUD the detector checks three contiguous square slots under each matched bar. The last two readable counts must agree, stay within 200 ms of each other and end by the reset frame with at most 100 ms of missing data. A null count means insufficient evidence. A zero means no visible square was detected. Badges, special effects and partial overlays may occupy the same area as equipment.

The grouping command compares the last three agreeing appearances of each slot. Every group member must match its representative in both alignment directions, allowing a one-pixel translation. The score is a similarity, never a probability. Review the underlying recording before inferring what a symbol means. Only the numeric references and similarity scores are retained. Group numbers are local to one run. Grouping across games belongs strictly after scoring.

Join the icon and event outputs by game, source frame and anchor index. Confirm their inventory digests first. Anchor indices are local to a window. The possible starting cells can be empty or ambiguous. No implied champion identifier carries across rounds.

### What a meter change means

The event command reads the first 10 seconds or stops sooner at a proposed endpoint. It requires two consecutive readable samples on each side of a change. Both readings before must exceed both readings after by at least 3 pixels for health or 6 for mana, or vice versa. At 10 Hz, the reported time is the first sample after the change. It can miss gradual changes. A discontinuity, a missing bar or a mana drop alone cannot identify a death, a specific cast or its source.

Review flags cover missing or one-sided opening anchors, an abrupt relocation of most visible bars, and loss of almost all visible bars for four samples. Flags retain the measurements for inspection. A clean flag list does not guarantee an uninterrupted recording. Exclude suspicious windows from aggregate diagnostics and report their number.

### Clock sensitivity

For each of two ranges (±500 ms and ±1,000 ms), compare the first ten seconds in 100 ms steps against the stored trace medians. A negative offset reads an earlier predicted time at the same video timestamp. Only compare observations with sufficient confidence and at least 80% simulated coverage for both studies at *every* offset in that range. Missing mana is excluded. Use the zero-offset error from the same subset as the baseline. Different ranges use different subsets.

Within each study, choose one shared offset by minimizing the equal-weight mean of health and mana errors on the other games. Hold all rounds of the evaluation game out together. Report the game-weighted errors before and after the shift. Pooled curves are descriptive only. This check does not establish a causal timing error and must never change already scored outcomes.


## 7. Identify visible deployments on new recordings

Install the optional recognition packages with `python -m pip install -e ".[recognition]"`. Use an audited Data Dragon 16.24.1 English catalog and the DINOv2 small ONNX encoder with the SHA-256 in `validation/identity.py`. Keep the video material, numeric feature banks and weights local. Building the item bank reads public references over the network. Inference and scoring run offline.

Use disjoint development and validation recordings. The development plan has an `openings` array. Each entry gives `game`, source `frame` and both deployments as lists of `[numeric_key, stars, cell]`. One gallery can cover many rounds. Use the registry and scan commands above to index the held-out recordings separately. The gallery rejects a repeated source ID or a repeated video digest. Different uploads of the same match still need a manual duplication check.

```sh
python -m s19sim.validation gallery dev-registry.json dev-plan.json encoder.onnx gallery.npz
python -m s19sim.validation item-bank en_US/tft-item.json symbols.npz --workers 4
python -m s19sim.validation identify registry.json scans.json encoder.onnx gallery.npz symbols.npz predictions.json --round 2-1
```

The last command prints the SHA-256 to record **before reviewing the boards**. Declare the round and selection rule before looking at the recordings. A correction file for `--clock-review` maps game IDs to objects containing a scanned `frame` and written `reason`. Review only the top clock strip for those corrections. Record an absent clock as a failed detection. A missed scan needs a separately documented supplemental candidate before any prediction. Never substitute an easier recording.

The recognizer samples through the reset frame. Each identity uses two views, numeric image descriptors and an initial mana-width check. Optional `--front-prior` subtracts 0.025 from long-range front-row candidates for a separate sensitivity analysis. It is disabled by default. Equipment uses 512-bit signatures and a median over readable views. Scores are similarities. A null key, cell, item or count is unresolved. A zero count means no slot detected. No later health, cast, portrait or settlement feeds the recognizer.

### Score the original forecast and export reviewed inputs

Collect a separate review without showing the annotator the predictions. Record all games, slots and uncertain evidence. The minimal example below uses a placeholder identifier and prediction digest.

```json
{
  "prediction_sha256": "<digest>",
  "boards": [{
    "game": "<video-id>", "round": "2-1", "frame": 1200,
    "left": [[0, 2, 0]], "right": [[1, 1, 0]],
    "items": [{"side": "right", "cell": 0, "slot": 0, "id": "DA_SpearOfShojin"}],
    "evidence": {"left": "Own panel and opening", "right": "Appearance only", "items": "Manual HUD review"}
  }]
}
```

Cells run from 0 through 27 per side. Row 0 faces the opposing team. Slots begin at 0 and must be contiguous. Check the review digest independently before unsealing. The scorer refuses partial reviews, extra board fields, duplicate cells and missing equipment owners.

```sh
python -m s19sim.validation opening-check predictions.json review.json scans.json en_US checked --seal <prediction-sha256> --review-seal <review-sha256>
```

* `checked/openings.json` preserves every reviewed visible unit, star, cell and ordered item ID. Unseen augments, trait choices, buffs and other hidden state remain unknown.
* `checked/assessment.json` counts correct accepted IDs, all detections, top candidates and missed or extra cells by side. A correct candidate on an abstention earns no accepted-ID credit. A board requires all units, slots and IDs with no extra detections or count flags. Review agreement depends on the strength of its evidence.
* `checked/plan.json` is a limited projection validated by the existing input reader. It maps supported items and lists proxies and omissions explicitly. `checked/reviewed-scans.json` records clock overrides separately from the raw scan. `checked/manifest.json` binds the outputs to both digests.
* Post-round portraits may support a separate retrospective identity check. They do not verify assignments to cells. Such reviews cannot establish a blind combat forecast. Keep them out of outcome validation and freeze a fresh set before testing a revised model.


### Occlusion and post-round evidence

Use `identify --check-occlusion` to look for a stable full bar that first becomes visible in the final three samples and flag repeated unmatched bar fragments. A fragment can suggest a cell. It cannot confirm stars, identity or item count. Keep sensitivity runs separate from the original result.

`panel-check` can read the player's damage panel from the standard 1080p layout. Once forecasts are sealed, supply a JSON array of jobs. Each includes the relative `prediction` path, its pinned `sha256`, a `game` ID, the source `frame` where the completed round's panel is visible and the number of portrait rows as `count`. Inspect the panel timestamp and row count independently. The command fetches catalog portraits to compare in memory, writes numeric evidence, and suggests unambiguous roster matches. A single unmatched portrait can produce a suggestion by elimination if initial mana is compatible. Mismatched counts, weak or duplicate portraits require review. This command never edits deployments or the sealed prediction.

```sh
python -m s19sim.validation panel-check panel-jobs.json en_US panels.json --workers 4
```


### Corroborating a weak clock match

With `identify --setup-clock`, the strict detector still has priority. If there is no strict match, the fallback requires exactly one candidate for the requested round. Its previous stage must agree with similarity at least 0.89, at least three fast countdown steps must be present and the reset must read 30 with similarity at least 0.70. The record identifies this as a second automatic method. This fallback does not create candidates or alter any raw scan. Check performance separately from manually confirmed clocks.
