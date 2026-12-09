# Plan: BYO-login AI providers, Effects tab, layout alignment

## 1. Use existing CLI logins (Claude Code, OpenCode, Antigravity)
Like bb/Traycer, we never read or copy OAuth tokens. We spawn the user's already
signed-in CLI as a subprocess, so auth stays inside each vendor's own tool.

- `AiProvider` gains `ClaudeCode`, `OpenCode`, `Antigravity` (serde snake_case).
- New module `src/ai/cli_agent.rs`:
  - `CliAgent { kind, binary, model }` → builds the `tokio::process::Command`:
    - claude: `claude -p --output-format json --json-schema <S> --tools "" --no-session-persistence [--model M]`
    - agy:    `agy -p --output-format json --json-schema <S> [--model M]`
    - opencode: `opencode run --format json [-m M]` (JSON parsed from text)
  - Prompt (stdin) = transcript of the OpenAI-shaped `messages` + tool schema,
    asking for `{"reply": str, "tool_calls": [{"name": str, "arguments": object}]}`.
  - Output is converted into an OpenAI-shaped `choices[0].message` payload so the
    existing `run_tool_rounds` loop, validation and `ToolExecutor` are reused.
  - `kill_on_drop(true)` so ticket cancellation / timeout kills the child.
    Output capped at the existing 4 MiB limit; 180 s timeout for CLI agents.
- `request_response` dispatches HTTP vs CLI by provider. `readiness_error`
  checks that the binary resolves on PATH (common install dirs added, since
  plugin hosts launch with a minimal PATH).
- Settings: three new provider radios, a "CLI path" override and optional model.
- Tests: command construction, payload translation, JSON extraction, missing binary.

## 2. Effects tab
- `src/dsp/effects/` – allocation-free `Chorus/Flanger` (modulated delay),
  `Reverb` (Freeverb-style comb+allpass, buffers sized in `activate`),
  `Delay` (feedback, tempo-free ms), `Distortion` (drive/tanh). Each has
  `set_sample_rate`, `reset`, `process(sample, &snapshot) -> f32`.
- `EffectsParams` nested in `SineParams` with stable ids prefixed `fx_`; every
  effect has `enabled` + `mix` and defaults to off (no change to existing presets/sound).
- `SineSynth::process` runs the summed mono voice sample through the chain
  (dist → flanger → chorus → delay → reverb) before the `tanh` limiter.
  Smoothers advanced once per sample in an `FxFrame` snapshot.
- New `Effects` main tab in the editor with one glass card per effect.
- AI tool schema picks up the new params automatically via the param registry
  (verify) and the system prompt mentions them.
- Tests: silence-in/silence-out, bypass is bit-identical, finite output, no allocs.

## 3. Alignment pass
- Settings overlay: fixed label column, consistent left edge, shared spacing
  tokens; radio rows, inputs, hints and about rows align to one grid.
- Glass CSS: unify paddings/gaps; card headers & knob labels centred; tab bar aligned.
- Verified by building, running GUI unit tests and a standalone screenshot check.

## 4. Quality
`cargo fmt`, `cargo clippy --workspace --all-targets --locked -D warnings`,
`cargo test --workspace --locked`, `qlty check --all` and `qlty smells --all`
all clean for touched code.
