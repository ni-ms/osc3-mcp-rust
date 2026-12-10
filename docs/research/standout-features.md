# Standout Features Research (2025–2026)

**Date:** 2026-12-10  
**Scope:** Research-backed product/technical opportunities for this repo (`osc3-mcp-rust`, a Rust triple-oscillator polyphonic synth: CLAP/VST3/standalone, Vizia GUI, AI Assist + Audio Copy).  
**Method:** Codebase review (`README.md`, `CLAUDE.md`, `src/params.rs`, `src/lib.rs`, `src/dsp/*`, `src/ui/*`, `src/ai/*`, `src/audio_copy/*`, `docs/plans/PRODUCT_IMPLEMENTATION_ROADMAP.md`) plus web research on current synth/AI-tool positioning (sources linked per section).

## Current baseline (what exists today)

- **Engine:** 3 oscillators (sine/square/triangle/saw), per-osc octave/freq/detune/phase/gain, per-osc unison (1–8 voices, detune/blend/volume). 16-voice polyphonic pool with oldest-voice stealing. No wavetable/sample/granular/spectral/noise oscillators.
- **Filter/mod:** 1 multimode filter (LP/HP/BP/Notch) with cutoff/resonance/drive and bipolar filter-envelope amount; separate amp ADSR + filter ADSR. No LFOs, no mod matrix, no macros, no MPE/aftertouch/mod-wheel routing.
- **FX:** Master chain (distortion, flanger, chorus, delay, reverb), all bypassed by default. Mono summed signal duplicated to stereo output (no true stereo spread/width engine).
- **AI:** AI Assist chat with tool calling (`get_state`/`set_parameter`/save/load/list presets) across OpenRouter, Google AI Studio, Ollama, and CLI-agent providers (Claude Code/OpenCode/Antigravity). Audio Copy decodes audio, does heuristic DSP separation (HPSS/band split), local FFT/envelope analysis -> preset, cloud multimodal "AI Match", and in-plugin preview playback.
- **GUI:** Vizia editor, tabbed oscillator/filter/FX/AI/Audio Copy workflow, knobs/sliders/graph, audition keyboard, settings overlay, JSON preset save/load via tools. No visual preset browser, no modulation visualization, no resizable/scalable UI controls exposed as product UX.
- **Hard constraints (shape every estimate):** audio thread is allocation-free (`assert_process_allocs`); voices/effects/previews are preallocated; smoothers must advance once per sample (`FrameParams::next`); param `#[id]` strings are stable public API; plugin IDs/class IDs are fixed; GUI/audio share `Arc<SineParams>` atomics (lock-free).

---

## 1) Sound-engine / functionality features

### Table stakes vs. differentiating (2025–2026)

| Area | Table stakes (buyers expect) | Differentiating now |
|---|---|---|
| Oscillators | Stable VA/wavetable, unison, detune/spread, basic shapes | Multiple *engine types* in one patch (wavetable + sample/multisample + granular + spectral, Serum 2 model), spectral/phase warps, audio-import -> oscillator source |
| Modulation | ADSRs + LFOs, drag/drop routing, mod matrix, visible modulation amounts | Per-voice random/mod sources, audio-rate/mod remapping, modulators as first-class creative objects, macro systems with clear ranges |
| Filters/voice | Good multimode filter, drive, keytrack, velocity | Dual/serial-parallel filters, comb/physical-model flavors, poly/mono/legato + glide curves, MPE voice expression |
| FX | Usable delay/reverb/chorus/distortion | FX routable as modulation destinations / per-voice or flexible insert-send routing, effect order, tempo sync, sidechain-style dynamics |
| Workflow/perf | Preset browser, undo, CPU-friendly | Render-and-evaluate sound matching, A/B, versioned preset provenance, "why this sounds like this" explainability |

Evidence: Serum 2 markets multiple oscillator types (wavetable/multisample/sample/granular/spectral), expanded modulation/routing and clip/arp workflow as core value ([Xfer Serum 2](https://xferrecords.com/products/serum-2)). Vital emphasizes spectral warping, drag-drop modulation with preview/remap, stereo modulation, MPE and text-to-wavetable ([Vital](https://vital.audio/)). Pigments positions 6 engines, drag-drop modulation, filters, FX, sequencing and workflow/preset usability ([Arturia Pigments](https://www.arturia.com/products/software-instruments/pigments/overview), [Pigments 6 review](https://synthanatomy.com/2025/01/arturia-pigments-6-review-and-sound-demo-a-deep-dive-into-physical-modeling-synthesis-and-filtering.html)). Phase Plant differentiates on modular generator/effect/lane architecture and deep modulation ([Kilohearts/Phase Plant context](https://www.pluginboutique.com/articles/1551-Kilohearts-Phase-Plant-Review-at-MusicRadar?srsltid=AY6E961aRR9mx16-cFqUrOojydVoX_vcZKUiJW_DvZ92DbixT9GPU16C)). Surge XT differentiates as open, deep modulation, MPE/microtuning/OSC, broad filter/FX set ([Surge XT](https://surge-synthesizer.github.io/)).

### Feature candidates

#### 1.1 Anti-aliased oscillator core + true stereo unison/spread
- **Why it stands out:** Not flashy, but it separates "demo synth" from "usable instrument." Current naive saw/square and mono-duplicated output limit perceived quality against Serum/Vital/Surge.
- **User value:** Cleaner highs, less harsh aliasing, wider pads/basses, better mix readiness.
- **Effort:** **M**. Add polyBLEP/minBLEP or bandlimited wavetable mip-maps for saw/square; keep oscillator API sample-based. Stereo requires voice/output path change (`process()` currently writes same sample to both channels) and a pan/spread param; precompute per-unison pan table at note-on/block, no alloc in process.
- **RT-safety notes:** Keep math branch-light and allocation-free; do not allocate tables per voice in `render`; add params with new stable IDs only (do not rename existing).
- **Sources:** Serum/Vital/Surge quality expectations ([Serum 2](https://xferrecords.com/products/serum-2), [Vital](https://vital.audio/), [Surge XT](https://surge-synthesizer.github.io/)).

#### 1.2 Modulation matrix (LFOs + envelopes + velocity + macros as sources/destinations)
- **Why it stands out:** Table stakes for modern synths; absence caps sound-design depth more than adding another waveform.
- **User value:** Movement, expressive patches, "make this wobble/react/open up" requests become real.
- **Effort:** **L**. Needs new param/model layer (mod slots, source, dest, amount, bipolar), LFO DSP nodes (preallocated), per-voice modulation application, and UI matrix/list. Must preserve existing direct param semantics; modulation should apply as offset to smoothed base values (respecting the "smooth once per sample" rule).
- **RT-safety notes:** Fixed-size mod slot array (no Vec growth in process); resolve destinations to indexed param handles at load/patch-apply, not string lookup per sample; avoid locks/alloc; keep `FrameParams`/voice render deterministic.
- **Sources:** Vital drag-drop/mod remap ([Vital](https://vital.audio/)); Pigments drag-drop modulation matrix ([Pigments](https://www.arturia.com/products/software-instruments/pigments/overview)); Serum/Phase Plant modulation depth as market baseline ([Serum 2](https://xferrecords.com/products/serum-2)).

#### 1.3 Wavetable oscillator mode (with import/position)
- **Why it stands out:** Strong market expectation (Serum/Vital/Pigments). Also creates a bridge to AI/audio features (audio -> wavetable).
- **User value:** Huge timbre range without abandoning familiar subtractive workflow.
- **Effort:** **L**. Requires wavetable data format, bandlimited mipmaps, phase/wt-position param, editor/import path, and memory budgeting. Can start with a small built-in table set.
- **RT-safety notes:** Wavetable buffers must be preallocated/owned outside process; no file I/O in audio thread; position smoothing once per sample; clamp all indexes.
- **Sources:** Serum 2 wavetable focus ([Serum 2](https://xferrecords.com/products/serum-2)); Vital wavetable + text-to-wavetable + custom import ([Vital](https://vital.audio/)).

#### 1.4 Noise oscillator / sub-osc / simple sample source
- **Why it stands out:** Low glamour, high utility. Needed for percussion, breaths, bass weight, and realistic reference matching.
- **User value:** More usable patches (plucks, snares, keys, basses) and better Audio Copy outcomes.
- **Effort:** **S-M**. Noise is S (add generator + level param, pre-seeded RNG state per voice, no alloc). One-shot/simple sample player is M (preloaded buffer, loop points optional, no disk streaming in process).
- **RT-safety notes:** RNG state per voice; sample buffers immutable/preloaded; no allocation/resampling on audio thread (or precompute).
- **Sources:** Roadmap already calls out noise/sample directions ([README](../../README.md), [Product roadmap](../plans/PRODUCT_IMPLEMENTATION_ROADMAP.md)); competitor engines include sample/noise paths ([Serum 2](https://xferrecords.com/products/serum-2)).

#### 1.5 MPE + expressive MIDI (pitch bend, mod wheel, aftertouch, per-note expression)
- **Why it stands out:** Increasingly expected in modern synths (Vital/Surge/Phase Plant ecosystem). Differentiates from "static" synths.
- **User value:** More expressive performance; better fit for modern controllers and ambient/bass sound design.
- **Effort:** **M-L**. Basic pitch bend/mod wheel/aftertouch is M (new params/routes + event handling). Full MPE per-note assignment is L (voice/note mapping, per-note pressure/slide/pitch, GUI/config).
- **RT-safety notes:** Extend event handling in `process()` only with fixed-size state; no per-event allocation; keep voice stealing deterministic.
- **Sources:** Vital MPE support ([Vital](https://vital.audio/)); Surge XT MPE/microtuning/OSC ([Surge XT](https://surge-synthesizer.github.io/)).

#### 1.6 Macros / "performance controls" with safe ranges
- **Why it stands out:** Turns complex patches into playable instruments; also ideal for AI ("make it darker" maps to macro moves).
- **User value:** Fast performance tweaking, fewer broken edits, easier learning.
- **Effort:** **M**. Add 4–8 macro params (stable IDs), mapping table in preset/schema, UI controls. Start with curated mappings per factory preset.
- **RT-safety notes:** Resolve macro targets to fixed indices at apply/load; no string parsing in process; clamp mapped values.
- **Sources:** Product roadmap already prioritizes macros ([Product roadmap](../plans/PRODUCT_IMPLEMENTATION_ROADMAP.md)); common in Pigments/Vital/Serum workflows.

#### 1.7 FX routing/order, tempo sync, and "effect as character"
- **Why it stands out:** Current FX exist but are static/master-only; modern users expect sync and routable color.
- **User value:** Delay/reverb/flanger musically lock to tempo; easier sound polishing.
- **Effort:** **M**. Tempo sync needs host transport tempo input (Nice-plug/context support check) and smoothed time conversion. FX order/routing is M-L depending on flexibility; fixed order switch is cheaper.
- **RT-safety notes:** All FX buffers already preallocated; tempo sync must be sample-accurate without allocations; avoid locks.
- **Sources:** Serum 2/Pigments/Surge all treat FX as core sound-design layer ([Serum 2](https://xferrecords.com/products/serum-2), [Pigments](https://www.arturia.com/products/software-instruments/pigments/overview), [Surge XT](https://surge-synthesizer.github.io/)).

#### 1.8 Voice modes: mono/legato/glide + voice allocator options
- **Why it stands out:** Essential for bass/lead playability; small feature, big musical payoff.
- **User value:** Better basslines/leads; avoids "toy synth" feel.
- **Effort:** **S-M**. Add mode params + glide time/curve; handle legato note retrigger rules in voice allocator.
- **RT-safety notes:** Keep allocation-free; glide via smoother/phase-continuous frequency target.
- **Sources:** Baseline expectation across modern synths (Surge/Vital/Serum class).

---

## 2) UI / UX ideas

### 2.1 Modulation visualization (what is moving what)
- **Why it stands out:** Vital/Pigments made modulation legible; users learn faster and trust the synth.
- **User value:** Immediate understanding of "why this is moving"; faster debugging of patches.
- **Effort:** **M**. Start read-only: show mod rings/values around knobs driven by published atomic/param state. Full drag-drop matrix editor is L.
- **RT-safety notes:** UI reads atomics/meters only; never touch audio objects. Publish modulation amounts via lock-free atomics at control rate (per block), not per-sample heap structures.
- **Sources:** Vital animated controls/mod preview ([Vital](https://vital.audio/)); Pigments color-coded modulation workflow ([Pigments](https://www.arturia.com/products/software-instruments/pigments/overview)).

### 2.2 Preset browser with tags, search, audition, and provenance
- **Why it stands out:** Table stakes; current save/load is tool/name based. Browser is where users feel product value in first 60 seconds.
- **User value:** Fast starting points; discoverability; confidence to explore.
- **Effort:** **M**. JSON index over existing preset dir (name/tags/author/date/source=manual/AI/audio-copy), search/filter UI, preview on click. Keep file format compatible.
- **RT-safety notes:** File I/O and indexing off audio thread (already consistent with AI/preset code); apply preset via existing command queue/param write path.
- **Sources:** Surge XT category patch browser/favorites ([Surge XT](https://surge-synthesizer.github.io/)); roadmap preset-browser priority ([Product roadmap](../plans/PRODUCT_IMPLEMENTATION_ROADMAP.md)).

### 2.3 Onboarding / "first sound in 30 seconds"
- **Why it stands out:** Many powerful synths lose beginners. A guided path complements the AI angle.
- **User value:** Lower intimidation; faster first win.
- **Effort:** **S-M**. Static "starter" panel: pick genre/role (bass/lead/pad/pluck), load curated preset, show 3 macro controls + "ask AI to change..." prompt chips.
- **RT-safety notes:** Pure UI/content; no DSP changes.
- **Sources:** UX best-practice emphasis on clarity/onboarding and reduced cognitive load ([UI/UX best practices](https://windmill.digital/insights/ten-ux-best-practices-for-optimal-user-experience-in-2024)); roadmap validation tasks ([Product roadmap](../plans/PRODUCT_IMPLEMENTATION_ROADMAP.md)).

### 2.4 Visual feedback that teaches synthesis
- **Why it stands out:** Vital's "see everything" is a major adoption driver; this codebase already has graph/keyboard/meter foundations.
- **User value:** Users connect ear to control (filter cutoff, envelope shape, osc mix).
- **Effort:** **S-M** per visual. Add ADSR curve preview, filter response curve, osc spectrum/scope snapshot (control-rate/UI-thread). Avoid heavy per-frame analysis on audio thread.
- **RT-safety notes:** Publish small snapshots (fixed arrays/atomics) from control/audio side at block rate; render in Vizia; no allocations in process.
- **Sources:** Vital visual feedback/animated controls ([Vital](https://vital.audio/)).

### 2.5 Resizable/scalable UI and crisp layout
- **Why it stands out:** Table stakes for plugin UX in 2025; fixed-feel UIs frustrate hi-DPI/laptop users.
- **User value:** Comfortable on small laptops and large monitors; accessibility win.
- **Effort:** **S-M**. ViziaState already stores size (`default_state` 960x640); add scale/zoom setting, persist it, audit layout for stretch/overflow. Full responsive redesign is M-L.
- **RT-safety notes:** UI only.
- **Sources:** General 2025 UI expectations (responsive, accessible interfaces) ([Gamma UI/UX best practices](https://gamma.app/docs/2025-UIUX-Best-Practices-oec6ey3iu2dpezw)).

### 2.6 Accessibility and interaction hygiene
- **Why it stands out:** Rarely prioritized in synth plugins; meaningful trust/quality signal.
- **User value:** Keyboard navigation, readable contrast, screen-friendly values, less mouse fatigue.
- **Effort:** **S-M** incremental. Better text contrast/size options, focus states, value readouts, keyboard increment for focused knob/slider, tooltips/units consistency, colorblind-safe accents.
- **RT-safety notes:** UI only.
- **Sources:** Accessibility as 2025 UX baseline ([Windmill UX best practices](https://windmill.digital/insights/ten-ux-best-practices-for-optimal-user-experience-in-2024)).

### 2.7 Undo/redo + A/B compare + "what changed"
- **Why it stands out:** Makes AI edits safe; turns experimentation into a workflow.
- **User value:** Confidence to try bold changes; quick recovery.
- **Effort:** **M**. Snapshot `PresetData`/param diffs before apply; bounded history stack off audio thread; A/B stores two snapshots.
- **RT-safety notes:** No undo logic in audio callback; apply via existing parameter-write path; cap history size.
- **Sources:** Roadmap P0/P-safe-editing emphasis ([Product roadmap](../plans/PRODUCT_IMPLEMENTATION_ROADMAP.md)).

### 2.8 Preset provenance and AI action log
- **Why it stands out:** Unique for AI-assisted synths; builds trust.
- **User value:** See which prompt/audio/provider produced a patch; reproduce or revert.
- **Effort:** **S**. Append metadata to preset JSON/chat model (prompt, provider/model, timestamp, source audio name hash) — schema extension, backward compatible.
- **RT-safety notes:** Off-thread file/UI only.
- **Sources:** Trust/explainability need implied by AI-music tool landscape; aligns with roadmap's "actual settings and auditionable differences" ([Product roadmap](../plans/PRODUCT_IMPLEMENTATION_ROADMAP.md)).

---

## 3) AI-native differentiators (build on existing AI Assist / Audio Copy)

This is the most plausible "stand out" wedge: big synths compete on engine depth; this project can compete on **fast, controllable sound-reaching workflows**.

### 3.1 "Safe Edit" proposals with locks, diff, and audition-before-apply
- **Why it stands out:** Most AI synth/chat tools apply opaque changes. A lockable, diffed, undoable proposal is a trust differentiator.
- **User value:** "Keep the attack and tuning; make the body warmer" becomes reliable.
- **Effort:** **M**. Build on existing `tool_schema` + `ParameterWrite` + preset capture. Add a proposal object (diff), parameter/group locks, preview-apply on a shadow snapshot, commit/revert.
- **RT-safety notes:** Reuse bounded command/application path (`apply_writes`); no new audio-thread work; keep all LLM/network off RT thread.
- **Sources:** Roadmap positions controlled refinement/locks/undo as core promise ([Product roadmap](../plans/PRODUCT_IMPLEMENTATION_ROADMAP.md)); AI synth market moving toward editable patch outputs, not just audio ([Intrect "How text-to-preset works"](https://intrect.io/blog/how-text-to-preset-works/)).

### 3.2 Audio Copy v2: render-and-evaluate matching (closed loop)
- **Why it stands out:** Current local matcher is heuristic; current cloud matcher is "guess params." A closed loop (propose -> render -> measure -> refine) is materially better and defensible.
- **User value:** Better reference matches, especially for bass/lead/pluck; honest confidence scores.
- **Effort:** **L**. Requires offline render path using same DSP engine (`FrameParams`/`Voice`/`EffectsChain`) in non-RT context, feature extraction (spectrum/envelope), bounded search (grid/random/Evolutionary) and top-N candidates.
- **RT-safety notes:** Run entirely off audio thread/background job; reuse preallocated DSP structs by constructing dedicated non-RT voices; never touch process() state. Cap CPU/time/iterations.
- **Sources:** Synplant 2 Genopatch demonstrates audio-seed -> synth-patch value ([Sonic Charge Synplant 2](https://rekkerd.org/sonic-charge-releases-synplant-2-with-genopatch-technology/), [KVR discussion](https://www.kvraudio.com/forum/viewtopic.php?t=595090&start=315)); roadmap P06 render-and-refine ([Product roadmap](../plans/PRODUCT_IMPLEMENTATION_ROADMAP.md)).

### 3.3 "Prompt chips" grounded in real parameters/macros
- **Why it stands out:** Generic chat is vague; parameter-grounded chips produce predictable outcomes and teach users.
- **User value:** One-click "darker", "more pluck", "wider", "less aggressive", "add movement" with visible diffs.
- **Effort:** **S-M**. UI chips map to prompt templates or direct macro/param recipes; can run with no LLM for deterministic actions, or via LLM for nuanced requests.
- **RT-safety notes:** No RT impact; bounded commands.
- **Sources:** Text-to-preset UX patterns emerging in AI synth tools ([Intrect](https://intrect.io/blog/how-text-to-preset-works/), [Augmented Signals](https://augmentedsignals.com/blog/ai-sound-design-text-to-synth/)).

### 3.4 Timbre-aware "why this sounds like this" explanations
- **Why it stands out:** Educational + trust feature competitors rarely offer. Builds on existing `get_state` and param catalog descriptions.
- **User value:** Learn synthesis while designing; understand AI changes.
- **Effort:** **S-M**. Deterministic explanation layer from param values/ranges (no LLM required) plus optional LLM phrasing. Highlight affected controls in UI.
- **RT-safety notes:** UI/control thread only.
- **Sources:** Roadmap learning/explanation objective ([Product roadmap](../plans/PRODUCT_IMPLEMENTATION_ROADMAP.md)).

### 3.5 Audio-to-macro/preset starting point from user samples (not just AI guess)
- **Why it stands out:** Bridges Audio Copy into the main synth workflow; "drop sound, get playable editable patch family."
- **User value:** Faster starting point from references; keeps result editable (unlike text-to-audio generators).
- **Effort:** **M** (improve local analyzer) to **L** (closed-loop). Start by mapping detected pitch/envelope/brightness/noisiness to osc/filter/amp/filter-env/FX with confidence labels.
- **RT-safety notes:** Off-thread analysis; cap clip length/sample rate work; reuse existing decode/separate limits.
- **Sources:** Synplant 2 sample-seed workflow ([Sonic Charge](https://rekkerd.org/sonic-charge-releases-synplant-2-with-genopatch-technology/)); Audio Copy already in codebase.

### 3.6 Provider-agnostic "local-first" AI mode with capability checks
- **Why it stands out:** Privacy/cost/offline story; many AI tools require cloud. This repo already has Ollama + CLI-agent support.
- **User value:** No API key, no upload, works in studio/offline; predictable cost.
- **Effort:** **S-M**. Improve capability matrix (tool-calling yes/no, audio-input yes/no), model suitability checks, graceful fallback, clear UX.
- **RT-safety notes:** No RT impact; existing network/process work already bounded.
- **Sources:** Existing README/provider design ([README](../../README.md)); local AI demand visible in open/local synth ecosystem ([Surge XT](https://surge-synthesizer.github.io/)).

### 3.7 Patch "variants" generator (N alternatives + diversity constraints)
- **Why it stands out:** Better than one-shot generation; supports exploration without losing intent.
- **User value:** Pick from 3–5 options (safer/darker/brighter/less CPU).
- **Effort:** **M**. Use existing tool loop to produce multiple candidate presets with constraints (e.g., lock envelope/pitch, vary filter/osc mix). Add compare/audition UI.
- **RT-safety notes:** Off-thread; apply one candidate at a time through bounded command path.
- **Sources:** Roadmap requires alternatives ([Product roadmap](../plans/PRODUCT_IMPLEMENTATION_ROADMAP.md)); text-to-preset tools emphasize editable variations ([Intrect](https://intrect.io/blog/how-text-to-preset-works/)).

### 3.8 AI-assisted preset tagging and semantic search
- **Why it stands out:** Makes growing preset libraries usable; low risk.
- **User value:** Search "warm punchy bass under 2s release" even in local presets.
- **Effort:** **S**. Local heuristic tags from params first (bright/dark/short/long/noisy/poly); optional LLM tagging offline.
- **RT-safety notes:** No RT impact.
- **Sources:** Preset browser/favorites/search are expected (Surge XT); semantic workflow complements AI positioning.

---

## 4) Recommended prioritized top-10 roadmap

Scoring lens: **User value x differentiation / effort**, while respecting RT-safety and this codebase's small team reality. "Quick wins" are early; big engine bets come after trust/workflow.

| Priority | Item | Why now | Effort | Depends on | Notes (RT-safety / codebase) |
|---:|---|---|---:|---|---|
| 1 | **Safe AI edits: diff + lock + undo/A-B** | Directly leverages existing AI tool path; biggest trust gain. | M | Existing `tools`/`parameter_access`/preset snapshots | Off-thread only; apply via bounded command queue; no DSP/process() changes. |
| 2 | **Preset browser (tags/search/favorites/provenance)** | Table stakes; exposes existing presets and AI outputs. | M | Preset schema/index UI | File I/O off-thread; keep schema backward compatible; no param ID changes. |
| 3 | **Anti-aliased oscillators + true stereo unison/spread** | Quality baseline; improves every patch and demo. | M | Oscillator/voice/output path | Precompute tables; no alloc in process; keep smoother-per-sample rule; add only new stable param IDs. |
| 4 | **Mono/legato/glide + pitch bend/mod wheel** | Big playability win for bass/lead; low architecture risk. | S-M | MIDI handling/voice allocator | Fixed-size event/state handling; no alloc; deterministic voice stealing. |
| 5 | **Prompt chips + "why this changed" explanations** | Makes AI usable for non-experts; low-risk differentiator. | S-M | AI chat UI + param catalog | Deterministic first; LLM optional; no RT impact. |
| 6 | **Audio Copy v2 (local closed-loop render-and-evaluate, bass/lead/pluck)** | Real differentiator if measurable; builds on existing Audio Copy. | L | Offline render harness + feature metrics | Strictly off audio thread; cap CPU/iterations; reuse DSP structs without touching live voices. |
| 7 | **Modulation system v1 (2 LFOs + mod matrix + macro targets)** | Table-stakes depth; unlocks movement and expressive AI edits. | L | Param/indexed destination design | Fixed-size mod slots; index destinations at apply/load; advance modulators once per sample; no string lookup in process. |
| 8 | **Noise/sub + one simple sample/wavetable source** | Expands useful sound families and matching quality. | M-L | Oscillator/source abstraction | Preload buffers/wavetables; no disk I/O in process; RNG per voice. |
| 9 | **FX polish: tempo sync + order + better mix controls** | Makes existing FX musically useful; good demo value. | M | Host transport access + FX params | Keep preallocated FX buffers; smoothed time params; avoid denormals/alloc. |
| 10 | **MPE / advanced expression + microtuning (evidence-gated)** | Differentiator for modern controllers; niche but sticky. | L | Voice/note expression architecture | Per-voice fixed arrays only; no alloc; careful compatibility with existing MIDI path. |

### Suggested release cuts

- **Beta (trust + playability):** 1, 2, 4, 5, plus small parts of 3.
- **Reference-matching release:** 6, plus 8 (noise/simple source) and preset/provenance polish.
- **Depth release:** 7, 9, 10 (after evidence/users request it).

### Metrics to decide what actually "stands out"

- Time from open/import prompt to "usable patch" (median).
- % of AI edits accepted without manual rollback.
- % of Audio Copy sessions producing a kept preset.
- Preset browser engagement (load/search/favorite rate).
- Crash/RT-allocation incidents (must be zero in release builds).
- CPU per voice at 48kHz (baseline vs. new features).

---

## Sources

### Product / competitor references
- Xfer Records, Serum 2: https://xferrecords.com/products/serum-2
- Vital Audio: https://vital.audio/
- Arturia Pigments: https://www.arturia.com/products/software-instruments/pigments/overview
- Arturia Pigments 6 review (Synth Anatomy, 2025): https://synthanatomy.com/2025/01/arturia-pigments-6-review-and-sound-demo-a-deep-dive-into-physical-modeling-synthesis-and-filtering.html
- Kilohearts Phase Plant review (MusicRadar via Plugin Boutique): https://www.pluginboutique.com/articles/1551-Kilohearts-Phase-Plant-Review-at-MusicRadar?srsltid=AY6E961aRR9mx16-cFqUrOojydVoX_vcZKUiJW_DvZ92DbixT9GPU16C
- Surge XT (official): https://surge-synthesizer.github.io/
- Surge XT 1.3.0 changelog: https://surge-synth-team.org/surge-xt/changelog/1.3.0/

### AI synth / AI audio workflow references
- Sonic Charge Synplant 2 Genopatch announcement: https://rekkerd.org/sonic-charge-releases-synplant-2-with-genopatch-technology/
- KVR Synplant 2 discussion (Genopatch details): https://www.kvraudio.com/forum/viewtopic.php?t=595090&start=315
- Intrect, "How Text-to-Preset Works" (2026): https://intrect.io/blog/how-text-to-preset-works/
- Augmented Signals, "AI Sound Design: Type a Sound, Get a Synth Patch": https://augmentedsignals.com/blog/ai-sound-design-text-to-synth/
- LIA, "10 Best AI VST Plugins for Music Production (2026)": https://liaplugin.com/blog/best-ai-plugins-music-production-2026/
- SoundVerse, "Best AI VST Plugins for Music Production": https://www.soundverse.ai/blog/article/best-ai-vst-plugins

### UX / workflow references
- Windmill, "10 UX best practices..." (accessibility/performance/minimalism): https://windmill.digital/insights/ten-ux-best-practices-for-optimal-user-experience-in-2024
- Gamma, "2025 UI/UX Best Practices" (accessibility, conversational UI): https://gamma.app/docs/2025-UIUX-Best-Practices-oec6ey3iu2dpezw

### Internal codebase references
- `README.md`
- `CLAUDE.md`
- `src/lib.rs`, `src/params.rs`, `src/parameter_access.rs`
- `src/dsp/voice.rs`, `src/dsp/oscillator.rs`, `src/dsp/filter.rs`, `src/dsp/effects/*`
- `src/ai/tools.rs`, `src/ai/tools_schema.rs`, `src/ai/bridge.rs`, `src/ai/llm.rs`
- `src/audio_copy/*`, `src/ui/editor.rs`, `src/ui/settings.rs`
- `docs/plans/PRODUCT_IMPLEMENTATION_ROADMAP.md`
