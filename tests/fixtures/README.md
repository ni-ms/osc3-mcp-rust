# Reliability compatibility baseline

These fixtures were captured on October 12, 2026 from the unchanged repository
at `579234f` before the reliability implementation. Capture ran in a temporary
archive of that revision while implementation proceeded in the main workspace.
The original plugin identity and 43 parameter-ID checks remain independently
defined in `tests/plugin_integration.rs`.

The JSON fixtures contain representative nondefault bass and pluck settings.
The v1 and unversioned bass files intentionally omit the later filter-envelope
fields. `preset-host-gestures.json` records all 43 normalized host values from
the original preset adapter. Regression tests read the fixed values; they do
not derive expected values from the bridge or a parameter catalog.

Each `.f32le` file is 8192 little-endian mono `f32` samples produced by the
actual plugin `process` path. The phrase starts notes 48, 55 and 60 at sample
offsets 0, 137 and 401, then releases them in the third 2048-sample block at
offsets 51, 183 and 311. The default, nondefault v1 bass and nondefault v2 pluck
patches each have 44.1 kHz and 48 kHz captures. The settled-patch adapter sets
enum/int values and initializes float smoothers to the recorded preset values,
matching the values consumed by processing after host smoothing has settled.

The comparisons permit at most `2e-4` sample error and `2e-5` RMS error for
platform floating-point differences. The fixtures exercise oscillator tuning,
phase, unison, filter mode/drive/resonance, both envelopes, polyphonic summation,
sample-offset note events, release and the output limiter. They contain only
audio synthesized by this repository; no external recordings or provider
responses are included. Regenerate only for an intentional sound-contract
change, with independent listening/parity evidence and an explicit revision.
