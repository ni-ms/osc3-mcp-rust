# Testing

Run the full regression suite before committing:

```sh
cargo test --workspace --locked
```

Run static checks as well:

```sh
cargo clippy --workspace --all-targets --locked
```

The suite runs without audio hardware, a display, API keys, or paid API calls.
HTTP tests bind to an ephemeral localhost port and return scripted responses.
Audio fixtures are generated in temporary directories that are removed on drop;
preset/config tests never read or write your personal settings. The first build
needs the usual Rust dependencies and platform libraries used by the application.

## Coverage

| Area | Regression checks |
| --- | --- |
| DSP | ADSR timing and release, waveform phase/frequency, oscillator reset, unison bounds and normalization, filter frequency responses and stability, velocity, monotonic voice age, filter-envelope modulation, shared parameter smoothing |
| Host integration | CLAP/VST3 identity, stereo layout, all 43 stable parameter IDs, initialization at multiple sample rates, silence, MIDI rendering and sample offsets, release, choke, reset, voice stealing, polyphony overflow, block-size consistency |
| Real-time path | Allocation guard around actual `process`, including voice stealing and preview playback; peak publication and decay |
| AI and presets | Every parameter maps to a distinct Begin/Set/End host gesture, range clamping, numeric strings, invalid arguments, enum aliases, capture/apply consistency, disk roundtrip, filename sanitization, legacy schema defaults, future/malformed preset rejection |
| AI transport | Provider settings/defaults, config migration and persistence, endpoints, authentication and JSON bodies, argument parsing, cancellation, mocked multi-round chat/tool execution, API errors, malformed responses, round cap, inline WAV upload and cloud matching |
| Audio Copy | Stereo WAV downmix, metadata, 30-second limit, decode errors, separation length and bass detection, silent-band pruning, ML fallback, local timbre matching, preview mixing/resampling/stop/replay, decode → separate → match → serialize/apply workflow |
| UI models | Tab selection/replacement, settings overlay navigation, chat busy/transcript/cancellation state, Audio Copy load/completion/error/cancel state and invalid stem indices |

Unit tests live beside the implementation in `src/**/*tests.rs` and `src/tests.rs`.
Public plugin integration tests live in `tests/plugin_integration.rs`; shared
fixtures and the host adapter live in `tests/support/mod.rs`. Keep the host
adapter's smoother initialization: the real plugin wrapper performs this step
before calling `process`.

The allocation guard is enforced in debug test builds by NIH-plug's allocator.
Keep CI's default debug test run even if you also run release tests.

## Adding regressions

For each behavior change or bug fix, add a test that fails with the old behavior.
Prefer assertions about observable audio, state, events, or errors over exact
implementation details. Use tolerances for DSP math and check frequency/energy
relationships instead of snapshots that depend on platform rounding. Preserve
host parameter IDs and plugin identity unless intentionally breaking compatibility.

CI runs the workspace suite and static checks before building/releasing bundles.

## Manual smoke checks

Automated tests do not guarantee that every host, driver, codec, or GUI interaction
works. Before a release, also check:

- Open the standalone app and load both plugin formats in a supported DAW.
- Play chords, release notes, stop/restart the host, change sample rate, and reload a saved host project.
- Drag, scroll, type into, and reset knobs; confirm automation recording and playback.
- Switch tabs, open settings, save a preset, reload it, and confirm UI values.
- Upload WAV/MP3/FLAC/OGG/AAC clips, separate, audition, stop, and apply a local match.
- With configured credentials or a local model, exercise AI send/stop, tool writes, and Audio Copy AI Match.

Live providers, native dialogs, visual layout, codec variants beyond generated
PCM WAV, plugin loading, and audio-driver behavior still require these checks.
