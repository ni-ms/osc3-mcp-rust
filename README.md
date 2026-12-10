# Triple Oscillator Synth

Build the Nice-plug CLAP and VST3 bundles with

```
cargo xtask bundle osc3-mcp-rust
```

Working in fl studio v25.1.1

## Sound audition

The keyboard below the tabs plays the current patch from C4 to C6. Click and
hold a key, or drag across keys to try a melody. Releasing the mouse lets the
patch's release envelope finish. This keyboard works independently of host MIDI.

## Tests

Run `cargo test --workspace --locked` before committing. The suite covers DSP,
plugin/MIDI processing, presets, AI transport with a local mock server, Audio Copy,
and UI tab state. It needs no audio device or API keys. See [TESTING.md](docs/TESTING.md)
for coverage, test conventions, and release smoke checks.

## AI assist configuration

The "AI ASSIST" and "AUDIO COPY" tabs support OpenRouter, Google AI Studio,
a local Ollama server, and three CLI-login providers (Claude Code, OpenCode,
Antigravity). Open the **settings gear (⚙) in
the top-right header** to set your API key and model — these are shared by both
tabs. Settings are stored **outside** the host project, in a per-user config file:

| OS      | Path                                                       |
|---------|------------------------------------------------------------|
| Windows | `%APPDATA%\TripleOscSynth\config.json`                     |
| macOS   | `~/Library/Application Support/TripleOscSynth/config.json` |
| Linux   | `~/.config/TripleOscSynth/config.json`                     |

The app **auto-generates this file with defaults on first launch** if it's
missing, so you can edit it directly instead of using the in-plugin ⚙ settings
(handy when running inside a host that doesn't forward clipboard paste). A
template is committed as [`config.example.json`](config.example.json) — copy it
to the path above and fill in your key. Format:

```json
{
  "provider": "open_router",
  "api_key": "PASTE_YOUR_OPENROUTER_KEY_HERE",
  "model": "google/gemini-2.5-flash",
  "gemini_api_key": "",
  "gemini_model": "gemini-3.8-flash",
  "ollama_url": "http://localhost:11434",
  "ollama_model": "llama3.1",
  "claude_cli_path": "",
  "claude_model": "",
  "opencode_cli_path": "",
  "opencode_model": "opencode-go/subq-savant-1.4-free",
  "antigravity_cli_path": "",
  "antigravity_model": "",
  "temperature": 0.7
}
```

The settings overlay (⚙) has three left-hand tabs — **AI**, **Color Scheme**
(placeholder), and **About** — and the AI tab lets you pick the backend with a
radio toggle:

- **OpenRouter** (`"provider": "open_router"`) — the hosted cloud gateway.
  - Create a key at [openrouter.ai/keys](https://openrouter.ai/keys).
  - `model` is any OpenRouter slug, e.g. `openai/gpt-4o`,
    `anthropic/claude-3.5-sonnet`, or the default `google/gemini-2.5-flash`.
- **Google AI Studio** (`"provider": "google_ai_studio"`) — the direct Gemini API.
  - Create a key at [Google AI Studio](https://aistudio.google.com/apikey).
  - Paste it into the **Google AI Studio API Key** field after selecting that provider.
  - `gemini_model` is a Gemini model ID (default `gemini-3.8-flash`), without
    OpenRouter's `google/` prefix. `gemini_api_key` stays separate from the OpenRouter key.
- **Ollama** (`"provider": "ollama"`) — a **local** server, no API key or
  network needed. Install [Ollama](https://ollama.com), run `ollama serve`, and
  `ollama pull <model>`. `ollama_url` defaults to `http://localhost:11434`;
  `ollama_model` is the local model name (e.g. `llama3.1`).
- **Claude Code** (`"provider": "claude_code"`) — reuses your existing
  `claude` CLI login. `claude_cli_path` optionally overrides the binary
  (empty resolves `claude` on `PATH` plus common install directories);
  `claude_model` optionally picks a model.
- **OpenCode** (`"provider": "open_code"`) — reuses your existing
  `opencode` CLI login. `opencode_cli_path` optionally overrides the binary;
  `opencode_model` is a `provider/model` slug (default
  `opencode-go/subq-savant-1.4-free`).
- **Antigravity** (`"provider": "antigravity"`) — reuses your existing `agy`
  CLI login. `antigravity_cli_path` optionally overrides the binary;
  `antigravity_model` optionally picks a model.

The CLI-login providers never read or copy the CLIs' credential files: the
plugin only spawns the already signed-in tool, so authentication stays inside
each vendor's own CLI. Plugin hosts often launch with a minimal `PATH`, which is
why the common install directories are searched too.

For every provider the model must support **tool calling**; the Audio Copy "AI Match"
additionally needs **audio input** (the OpenRouter default does both — most
local Ollama models do not, so Audio Copy is best used with OpenRouter or Google AI Studio).

- Never commit a real key. Treat the file as a secret.

## Audio Copy recording (macOS)

The Audio Copy tab can upload a file or record audio. Recording sources:

- **System Audio (macOS Process Tap)** — captures desktop/output audio natively on macOS 14.2+ (Core Audio process tap). Requires macOS permission for system audio capture.
- **Input device (cpal)** — records from a selectable input device (microphone or a loopback device such as BlackHole). Works as the cross-platform fallback.

For a bundled standalone macOS app, add these Info.plist usage strings so the OS can prompt for access:

- `NSAudioCaptureUsageDescription` — required for system audio capture (process tap / desktop audio).
- `NSMicrophoneUsageDescription` — required when recording from a microphone input device.

If capture is denied, the UI shows the error; users can grant access in System Settings > Privacy & Security and pick a loopback input device (e.g. BlackHole) as an alternative.

## Sound design ideas

- Add a noise option
- Custom waves (Using bezier?)
- Reverb option Frequency gain, phase, detune
- add wt position
- inspiration:
  ![img_1.png](docs/images/img_1.png)
- Multiple wavetable oscillators (2–3 minimum)
- WaveTable Position, Phase, Coarse/Fine tuning, Volume
- Unison: Detune, Blend, Spread, Phase Randomization

## Product roadmap

- [Product implementation roadmap](docs/plans/PRODUCT_IMPLEMENTATION_ROADMAP.md)
