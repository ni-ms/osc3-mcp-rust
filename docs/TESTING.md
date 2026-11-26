# Testing

## Test names

Use descriptive `snake_case` names. Prefer `subject_observable_behavior`, adding
`_when_condition` when the condition distinguishes two cases. For example,
`send_keeps_draft_when_network_is_busy` identifies both the trigger and the
expected result in Cargo's failure output. The module path can supply the
subject. Rust discovers tests through `#[test]`, so a `test_` prefix is optional.

Run the full regression suite before committing:

```sh
cargo test --workspace --locked
```

## Branch coverage

Use Rust nightly with the `llvm-tools-preview` component and `cargo-llvm-cov`
to measure the workspace. The regression suite uses local HTTP fixtures. The
branch coverage target is at least 95% of instrumented project branches.

```sh
mkdir -p target/coverage-current
cargo +nightly llvm-cov --workspace --locked --branch --lcov \
  --ignore-filename-regex '/vendor/' --output-path target/coverage-current/workspace.lcov
cargo +nightly llvm-cov report --branch --json --summary-only \
  --ignore-filename-regex '/vendor/' --output-path target/coverage-current/summary.json
qlty coverage transform --report-format lcov --output target/coverage-current/qlty.jsonl \
  target/coverage-current/workspace.lcov
```

Read `data[0].totals.branches` in the LLVM summary for the covered count,
total count and percentage. Qlty converts the same LCOV file to line hits.


Run formatting and static checks as well:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked
qlty check --all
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
| Real-time path | Fresh callback threads, replacement near EOF, rapid Play/Stop/Play, rate changes, full SPSC queues and control-side reclamation; allocation/deallocation guard around actual `process`, including voice stealing and preview playback; peak publication and decay |
| AI and presets | Independent canonical catalogue routing, host-derived tool metadata, original ranges/defaults/groups/units/smoothing/conversions, extreme integer clamping and ordered preset batches; every parameter maps to a distinct Begin/Set/End host gesture, range clamping, numeric strings, invalid arguments, enum aliases, capture/apply consistency, disk roundtrip, filename sanitization, legacy schema defaults, future/malformed preset rejection |
| AI transport | Provider settings/defaults, config migration and persistence, endpoints, authentication and JSON bodies, argument parsing, cancellation, mocked multi-round chat/tool execution, API errors, malformed responses, round cap, inline WAV upload and cloud matching |
| Audio Copy | Stereo WAV downmix, metadata, 30-second limit, decode errors, separation length and bass detection, silent-band pruning, ML fallback, local timbre matching, preview mixing/resampling/stop/replay, decode → separate → match → serialize/apply workflow |
| UI models | Identified cancel/restart and reversed completion, upload generations, root-model retention through real view construction/removal, shutdown rejection, settings overlay navigation, chat busy/transcript/cancellation state, Audio Copy load/completion/error/cancel state and invalid stem indices |

Unit tests live beside the implementation in `src/**/*tests.rs` and `src/tests.rs`.
Public plugin integration tests live in `tests/plugin_integration.rs`; shared
fixtures and the host adapter live in `tests/support/mod.rs`. Keep the host
adapter's smoother initialization: the real plugin wrapper performs this step
before calling `process`.

The allocation guard is enforced in debug test builds by Nice-plug's allocator.
Keep CI's default debug test run even if you also run release tests.

## Adding regressions

For each behavior change or bug fix, add a test that fails with the old behavior.
Prefer assertions about observable audio, state, events, or errors over exact
implementation details. Use tolerances for DSP math and check frequency/energy
relationships instead of snapshots that depend on platform rounding. Preserve
host parameter IDs and plugin identity unless intentionally breaking compatibility.

CI runs the workspace suite and static checks before building/releasing bundles.

## Reliability phase evidence and contracts

The October 12, 2026 baseline at `579234f` was 86 passing tests, Clippy completing
with warnings, and formatting failing. Formatting-only changes were applied first;
the isolated patch is retained for this session at
`/private/tmp/tonemorph-formatting.patch`. Pre-change fixtures are documented in
[tests/fixtures/README.md](../tests/fixtures/README.md). Do not regenerate them from
the changed implementation to make a comparison pass.

`SineParams` remains the live host authority. Each editor initializes its chat and
Audio Copy models above disposable tab content and shares one runtime/HTTP client.
Each feature owns a `JobOwner`; workers hold weak-authority tickets with unique IDs,
fresh cancellation and, for Audio Copy, a source generation. Stop, Clear, upload
replacement and model destruction invalidate work. Both result presentation and
command execution check identity; a stale command never emits a new host gesture.
Local matching inherits the preset captured when Match was pressed.

Process-wide admission permits at most two CPU tasks, four AI operations and two
native file pickers, without a pending queue. A native picker is not interruptible
by our cancellation token and retains its own permit until dismissed; it does not
occupy CPU processing admission. Decode/local stages have a 60-second budget and
separation 120 seconds, checked between packets/FFT stages. Decode retains the
30-second cap and supports rates through 384 kHz, with a bounded codec packet.
Separation/local matching reject inputs exceeding 11,520,000 samples or 384 kHz.
Synchronous filesystem/codec calls themselves are not preemptible; these are
cooperative limits, not hard wall-clock guarantees. Multi-instance performance
under actual audio load remains unmeasured.

HTTP connections have a 10-second deadline. Each request including body consumption
has a 60-second deadline, cancellation is polled every 10 ms, and response bodies
are capped at 4 MiB. Chat retains eight request rounds and Audio Copy six; these
limits do not cap individual calls per response. Provider configuration still
reloads when an operation starts. Credentials and running jobs remain outside host
and preset state.

Preview transport uses two preallocated SPSC queues of 32 slots. The callback owns
the cursor/current clip and one pending command. It never takes the producer's
control mutex and consumes at most 32 commands per block. When retirement is full,
it retains ownership and defers replacement. Control-side reclamation destroys
retired buffers on submissions/explicit reclamation; idle retention is bounded.
Shutdown invalidates older auditions and guarantees silence at the next callback
boundary, retaining payloads until they can be retired. Plugin destruction must
follow stopped processing; retained clips/queues are destroyed on that lifecycle
thread. Mono summation, 0.9 gain and nearest-sample resampling are unchanged.

Tool arguments must be objects with recognized fields and required values. Numeric
strings remain accepted; numeric integer inputs round to nearest, ties away from
zero, while integer strings must parse as integers. Nonfinite/overflow values and
unknown enums fail before gestures or disk writes. Finite range clamping and valid
enum aliases remain supported. Entire preset documents are validated before the
first gesture or save, retaining the historical flat formats and missing-field
defaults. Preset reads consume at most 1 MiB plus a sentinel byte, including when
a file grows during reading; oversized input is rejected before parsing.

Commands have queued, applied, failed, timed-out and cancelled outcomes. UI handling
acknowledges queueing only. After queue acknowledgement, the worker waits up to two
seconds to observe requested unmodulated normalized atomics (tolerance `1e-6`);
UI acknowledgement itself has a two-second deadline. A timed-out undelivered
command is rejected when it eventually reaches the UI. A queued unresolved write
blocks dependent reads, saves and later writes for that operation. Tests exercise
both actual unmodified atomics and a deterministic simulated deferred host with a
nondefault observed value; they do not establish host support.

Readback proves only that the values were observed at that instant. It cannot prove
a cross-parameter transaction, durable host state, automation recording, one DAW
undo action, or unchanged values after acknowledgement. Stop does not retract
host gestures already queued. Existing state reads/preset capture use effective
modulated values, while application confirmation observes unmodulated base values;
active host modulation may therefore produce a different captured patch. Reads of
multiple atomics are not simultaneous snapshots. Real-host deferred application,
inactive processing and active-automation behavior must be verified separately.
Atomic persistence remains P13 work.

Release bundling must explicitly select the plugin release profile, independently
of the helper profile:

```sh
cargo run --locked --package xtask --release -- bundle osc3-mcp-rust --release --locked
```

Final native macOS CLAP/VST3 bundles were rebuilt and inspected, including matching all 17 Mach-O
executable/data sections to the release library and checking the bundle signatures.
Required plugin exports and executable permissions were also checked. This is
packaging evidence, not host loading or distribution signing/notarization.
CI keeps verification read-only and transfers its verified bundles to the existing
master-only publishing job. No publication occurred during this implementation.

Final verification for this phase: `cargo fmt --all -- --check` passed;
`cargo test --workspace --locked` passed **131 tests** (115 library, 3 standalone,
13 integration); `cargo clippy --workspace --all-targets --locked` completed with
warnings, including upstream future-compatibility and existing UI/DSP lint warnings.
The ignored manifest-key warnings are resolved. `git diff --check` passed.
The standalone `--help` smoke check passed. A dummy-backend GUI launch first failed
to create an OpenGL context inside the sandbox; with desktop access it reached
editor/stylesheet initialization. The unbundled executable was not exposed to the
available UI automation, so no visual interaction or native-dialog check is claimed.
The test process was closed. DAW/device checks and sustained load remain external.

## P11 canonical access verification

At the clean starting revision `5c5569b`, 131 tests and formatting passed. P11 adds
13 regressions; final checks passed **144 tests** (128 library, 3 standalone,
13 integration), formatting and diff whitespace. Clippy completed with existing
warnings. HTTP tests used only local scripted mock servers.

`src/parameter_access.rs` is the control-side catalogue and typed host adapter.
Host definitions in `src/params.rs` remain authoritative and unchanged. Preset
capture/application and tool writes use the same mapping; the explicit flat preset
DTO retains all names and legacy defaults. `src/ai/bridge.rs` only adapts the AI
state JSON shape and delegates older test entry points. The three one-shot GUI
actions use the neutral gesture helper; continuous knob gestures and DSP remain
unchanged. No catalogue/JSON lookup is used by audio processing.

Expected IDs, names, defaults, ranges, groups, units, smoothing and value conversions
in `src/parameter_access_tests.rs` are independent of the catalogue. Every parameter
also has a distinct nondefault read/capture/write/readback check. Static historical
preset/gesture and audio fixtures remain unchanged; do not derive their expected
values from the catalogue. Tool schema tests verify exact saved-format names,
actual host numeric bounds and enum aliases. Queued/direct preset gestures are
compared in full historical order.

Integer input is clamped to the host's actual range before Nice-plug normalization:
its intermediate i32 subtraction otherwise overflowed for representable extremes.
Numeric integers still round nearest/ties-away; integer strings remain integer-only,
and values outside i32 are rejected. The regression exercises both extremes on
all six integer controls, with balanced gestures and explicit expected host IDs.

P11 does not expand the host guarantees above. Real DAW recall/automation and visual
GUI/provider smoke checks remain unverified; no release or publication was made.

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
