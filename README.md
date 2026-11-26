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
and a local Ollama server. Open the **settings gear (⚙) in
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

For every provider the model must support **tool calling**; the Audio Copy "AI Match"
additionally needs **audio input** (the OpenRouter default does both — most
local Ollama models do not, so Audio Copy is best used with OpenRouter or Google AI Studio).

- Never commit a real key. Treat the file as a secret.

Todo:

- Migrate to vizia - DONE
- Finish pending tasks:
- Add phase offset / detune - DONE
- Add an adsr
- Add a noise option
- Custom waves (Using bezier?)
- Reverb option Frequency gain, phase, detune
- add wt position
- inspiration:
  ![img_1.png](docs/images/img_1.png)
- Multiple wavetable oscillators (2–3 minimum)
- WaveTable Position, Phase, Coarse/Fine tuning, Volume
- Unison: Detune, Blend, Spread, Phase Randomization

## Project plans

- [Product implementation roadmap](docs/plans/PRODUCT_IMPLEMENTATION_ROADMAP.md)
- [Refactoring plan](docs/plans/REFACTOR_PLAN.md)
