# GUI test tools (macOS)

Agents and humans can see and drive the real standalone app with these.

- `shot.sh <out.png> [tab]` — builds debug, launches the app on a tab, screenshots
  the window (Retina: 2 px per point). Leaves the app running.
- `bin/click osc3 <x> <y> [hold_us]` — clicks at window-relative **points**
  (= screenshot pixels / 2). Moves the cursor first (vizia needs the move).
  `hold_us` holds the button, e.g. `2500000` to hold a key 2.5 s.
- Several copies open? `shot.sh` writes the debug app's pid to `target/app.pid`;
  prefix commands with `TARGET_PID=$(cat target/app.pid)` so clicks hit the right window.
- The first click on an unfocused window only focuses it; click an empty spot first.
- `bin/winid osc3` — window id, for `screencapture -x -o -l<id> out.png`.
- Hear the app: `cargo test --lib system_tap_probe -- --ignored --nocapture`
  records 3 s of system audio and prints the peak. Click/play during it.
  Peak 0.0000 = silence.
- `TONEMORPH_TEST_TONE=1` (debug builds) holds middle C, to test audio without the GUI.
- `TONEMORPH_START_TAB=<tab>` (debug builds) opens on a tab.
- Use `AUDIO_ARGS="--backend dummy"` with shot.sh for silent screenshot-only runs.

Read the screenshot with your image viewer/Read tool after each change.
Never assume a change works without a screenshot or probe measurement.
