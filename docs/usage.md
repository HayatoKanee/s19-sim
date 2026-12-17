# Running experiments

Use Rust stable with Cargo. Commands below assume a POSIX shell or PowerShell 7.4+ with native byte redirection. Older Windows PowerShell can transcode redirected output. Write UTF-8 JSON Lines if saving a trace. Run `cargo build --release --locked --workspace` first. Set the executable paths to match your Cargo target directory.

```sh
target/release/s19sim season 19 baseline
target/release/s19sim season-compact 19 baseline > match.jsonl
target/release/s19sim replay match.jsonl
target/release/s19view match.jsonl --out replay.html --round 4-1 --seat 1
```

## Which rules does a replay use?

A saved trace carries its own version. Pass the file directly to `s19sim replay` or `s19view`. Both verify the actions and outcome using that version. A compact trace regenerates frames from the recorded actions. A full trace also checks each stored frame.

| Viewer label | Trace identifier | Base PvE drops |
| --- | --- | --- |
| Season v2 | `season-19.1c-v2` | One bundle per stage for the lobby. Players open their own orbs. |
| Season | `season-19.1c` | Each seat draws its own bundle unless an input row fixes it. |
| Client v4 | `s19sim/4` | Separate comparison model. |

A new match uses Season v2 by default. The same seed can produce a different match under another profile. To recreate the [README fight](../README.md#replay-this-fight), append `examples/season-per-seat-v1.json` after `baseline` in the `season-compact` command above. Keep the same seed, policy and any original options when recreating older runs.

## Replay controls

Open the HTML file locally. It has no remote dependencies. The viewer verifies every recorded decision and settlement before writing a report. With compact traces, it also regenerates the missing combat frames using the recorded actions and seed. It refuses to overwrite an existing document.

| Control | What it shows |
| --- | --- |
| Round and player menus | Switch fights or rotate the board into the other player's perspective. Keeping the same fight preserves the tracked actor and tick. |
| Portrait or roster row | Track the individual even with duplicate champions. Mint and coral represent the two teams. The blue bar shows mana. White on the health bar marks shields. |
| Target | Follow the current target. The arrow and dashed outline mark the selected unit's lock. Toggle **All targets** or press **T** to see other locks. |
| Items | Gold pips count equipped items. Purple indicates additional opening effects. The detail panel lists the items and available recipe components. |
| Event log | Filter launches, casts, hits, movement and target changes. Faded entries are later in the recording. Click a row to seek. A hit opens the packet, its school, resistance, block and HP loss. |
| Timeline | The step curve shows the tracked actor's fraction of mana at each tick. White marks indicate basic attacks, mint marks indicate hits and gold marks indicate casts. |
| Time field or **J** | Type a time in seconds and press Enter. The viewer selects the nearest simulated tick. |
| **←** / **→** | Step one frame, exactly 0.25 simulated seconds. |
| **[** / **]** | Jump to the tracked actor's previous or next cast. |
| **Space**, **Home**, **End** | Play or pause, jump to the start or jump to the end. |
| Keyboard icon | Find the shortcuts and a link to the current frame. The recipient needs the same report. |
| **Full match** | Inspect pre-action observations and actions, then replay all remaining decisions and fights. A selected player's elimination switches continuous playback to the eventual winner. |

The board coordinate A1 is at the top left from the viewing seat. The lower four rows are the viewer's side. Combat uses eight rows. Planning uses four local rows with row 1 nearest the opponent. The seat selector counts from 1. The local actor indices and frame indices in links count from 0.

Try `replay.html#round=4-1&seat=1&frame=14&actor=8` on the README trace. Ziggs has 50/50 mana. At frame 15 the ledger records a cast. At frame 17 its damage reaches multiple recipients. The board aggregates displayed packets per target for the selected unit on that tick. The log keeps the individual packets. Damage dealt accumulates HP removed, so shields and overkill can make the numbers differ.

Use `replay.html#plan` for the planning view. The opening defaults to 4-1 if available, then the first available player fight. Specify an earlier round or seat explicitly for a player eliminated before that round.

## Local portraits

The viewer includes square portraits and bilingual labels. `--no-art` suppresses embedded pictures. `--portraits DIR` can override files by numeric key such as `0.png` or the original icon basename. PNG, WebP and JPEG are accepted up to 512 KiB per file. **Add portraits** in the planning view accepts local overrides for the current tab.

```sh
target/release/s19view match.jsonl --out local-art.html --ddragon /path/to/16.24.1 --lang en
target/release/s19view match.jsonl --out text.html --no-art --lang zh
```

`--ddragon` expects the directory containing `img/tft-item`, `img/tft-augment` and `img/tft-trait`. Missing icons fall back to labels, component symbols or numeric IDs. The viewer does not read gameplay values from this directory. A generated document contains the pictures it uses and the entire match. Share it only when you have permission to share both.

## Headless combat

```sh
target/release/s19sim sample calibrated examples/resistance.json
target/release/s19sim explain-damage calibrated examples/resistance.json 0
target/release/s19sim verify-damage examples/resistance.json 128
target/release/s19sim verify-damage examples/bias-and-instruments.json 128
target/release/s19sim forecast calibrated examples/resistance.json new-forecast.json
```

`sample` counts wins, draws, elapsed ticks and signed results. `measure` emits frames and individual contacts, which can produce large files. `explain-damage` takes a zero-based draw index. `verify-damage` compares two independent executions, recalculates mitigation with rational arithmetic and checks final HP damage and shield absorption per actor. It runs the calibrated profile with 128 seeds per opening unless you specify another count.

The forecast command creates a new file and reports its digest. Freeze that digest before collecting separate labels. See [the validation notes](status-19.1c.md) and [Rust interface](rust.md).

## Plug in a policy

A policy can read `Game::observation(seat)`, choose one ID from its `legal` array, then pass the IDs to `Game::step` in the order of `Game::ready()`. Keep actions in that order even when fewer than eight players remain. Use `Capture::None` for rollouts, `Capture::Compact` for decision traces and `Capture::Frames` when you need every combat frame. The [replay tests](../tests/legacy.rs) illustrate trace construction.
