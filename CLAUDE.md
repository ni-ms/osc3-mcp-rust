# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

A polyphonic triple-oscillator synthesizer plugin written in Rust on top of
[`nice_plug`](https://codeberg.org/RustAudio/nice-plug) (audio/plugin framework) with a
[`vizia_plug`](vendor/vizia_plug) GUI. It builds as **CLAP + VST3**
plugins and as a **standalone application**. The workspace uses Rust 2024 and the local Vizia adapter.

## Commands

```sh
# Build the plugin bundle (CLAP + VST3) -> target/bundled/
cargo xtask bundle osc3-mcp-rust --release

# Run the standalone host (opens the GUI in a window with audio I/O)
cargo run                 # debug; cargo run --release for realtime-usable audio

# Type-check / compile without bundling
cargo build
cargo clippy

cargo fmt
```

- The plugin lives in the `[lib]` (`crate-type = ["cdylib", "lib"]`); `src/main.rs` is an
  auto-detected binary that exports the standalone host through Nice-plug.
- Run `cargo test --workspace --locked` for the regression suite and
  `cargo clippy --workspace --all-targets --locked` for static checks. See `docs/TESTING.md`
  for coverage and manual host/GUI smoke checks before releasing.
- Cross-compiling to Windows uses the GNU target with `x86_64-w64-mingw32-gcc` as the linker
  (configured in `.cargo/config.toml`).

## Real-time safety constraint (important)

`nice_plug` is built with the **`assert_process_allocs`** feature. Any heap allocation on the
audio thread (inside `SineSynth::process` and everything it calls) will **panic at runtime**.
Keep `process()` and the DSP types allocation-free: no `Vec`/`String`/`Box`/format!/locks
that allocate. Allocate up front in `Default`/`activate` instead. This is why the voice
pool is pre-sized in `SineSynth::default`.

## Architecture

The signal flow and ownership span several files; the big picture:

**Parameters are the single source of truth and are thread-safe.** `SineParams` (in
`params.rs`) is the `#[derive(Params)]` struct. The three oscillators share one
`OscillatorParams` definition nested via `#[nested(id_prefix = "osc1", ...)]`; filter and
envelope are likewise `FilterParams`/`AdsrParams` sub-structs. `nice_plug` stores values in
atomics, so `Arc<SineParams>` is shared freely between the GUI and audio threads without
locks. The GUI never keeps its own copy of param values.

**Audio path** (`lib.rs` + `dsp/`): `SineSynth` owns `Arc<SineParams>` and a fixed
`Vec<Voice>` (`NUM_VOICES` = 16). `process()` handles MIDI (voice allocation / oldest-voice
stealing via the monotonic `Voice::age` counter), syncs unison voice counts once per block, then per output sample
builds a `FrameParams` snapshot and sums all active voices. The DSP primitives live in `dsp/`
(`oscillator.rs`, `filter.rs`, `envelope.rs`, `voice.rs`) and are pure `f32` math with no
`nice_plug` dependency, each voice running `UnisonOscillator ×3 → BiquadFilter → Envelope`.
Each voice owns **two** `Envelope`s: the amp envelope (gates output) and a filter envelope
that runs in lockstep and scales the cutoff by `2^(filter.env_amount * level)` octaves
(`env_amount = 0`, the default, leaves the filter static). Params: `filter.env_amount` plus
the `fenv_`-prefixed `filter_env: AdsrParams` in `SineParams`.

> **Smoothers must be advanced exactly once per sample.** `FrameParams::next` (in
> `dsp/voice.rs`) calls every `param.smoothed.next()` once and the resulting snapshot is
> shared across all voices. Do **not** call `.smoothed.next()` inside the per-voice loop — N
> active voices would advance each smoother N× per sample (this was a fixed bug).

**Editor and AI.** The editor registers widget styles and owns the chat and Audio Copy
models across tab changes. Both features use the shared provider runner in
`src/ai/llm.rs`. Parameter edits use the typed host adapter in
`src/parameter_access.rs`. Continuous knob drags keep one gesture open until release.

Provider settings, presets, cancellation and preview ownership are documented in
the [README](README.md) and [testing guide](docs/TESTING.md).

## Conventions

- Plugin identity is set in the `Plugin`/`Vst3Plugin`/`ClapPlugin` impls in `lib.rs`
  (`VST3_CLASS_ID`, `CLAP_ID`, etc.). The VST3 class ID is a fixed 16-byte string — changing
  it breaks host project compatibility.
- Param `#[id]` strings are the host's stable handle for automation/presets; renaming one
  breaks saved state. Treat them as a public API.
- `xtask/` is the standard `nice_plug_xtask` build helper; `cargo xtask bundle <name>` is the
  only supported way to produce distributable plugin bundles.
