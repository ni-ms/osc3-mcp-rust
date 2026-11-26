# ToneMorph Product Implementation Roadmap

**Project:** `osc3-mcp-rust`  
**Prepared:** October 7, 2026  
**Development model:** One developer working part-time; planning assumption of approximately 10 hours per week  
**Status:** Product backlog with the reliability implementation and canonical parameter access (P03–P11) in place. External host/GUI acceptance remains open; later product additions are still proposed.
**Product objective:** Help electronic music producers reach a useful, playable, editable sound through reference audio, controlled natural-language refinement, and dependable auditioning.

This roadmap turns the product review into an implementation program. It covers engineering, interaction design, evaluation, distribution, and commercial validation. It is intended to be used as a backlog and a decision framework, rather than a promise to implement every feature regardless of evidence.

The recommended delivery strategy has two releases:

1. **An early editing beta:** a reliable instrument with controlled AI proposals, locks, undo, a curated preset browser, basic performance controls, and documented support for a small host/platform matrix.
2. **A reference-matching release:** a focused workflow that turns an isolated bass, lead, or pluck recording into several useful editable patches, evaluates them through the actual synth engine, and supports guided refinement.

If producers do not value the editing beta enough to pay for it, keep the trial free and direct development toward the reference workflow. The earlier milestone should provide evidence, not force the business to sell a weak intermediate product.

## Contents

- [1. Product Definition and Scope](#1-product-definition-and-scope)
- [2. Current Baseline and Relationship to the Refactor Plan](#2-current-baseline-and-relationship-to-the-refactor-plan)
- [3. Delivery Milestones and Part-Time Budget](#3-delivery-milestones-and-part-time-budget)
- [4. Architecture and Data Ownership](#4-architecture-and-data-ownership)
- [5. Safe Editing and Shared Engine Foundations](#5-safe-editing-and-shared-engine-foundations)
- [6. Reference-to-Patch Implementation](#6-reference-to-patch-implementation)
- [7. Presets, Performance Controls, and Learning](#7-presets-performance-controls-and-learning)
- [8. Distribution and Commercial Validation](#8-distribution-and-commercial-validation)
- [9. Verification and Release Gates](#9-verification-and-release-gates)
- [10. Implementation Backlog and Suggested Change Boundaries](#10-implementation-backlog-and-suggested-change-boundaries)
- [11. Risks, Decisions, and Scope Controls](#11-risks-decisions-and-scope-controls)
- [12. Weekly Execution and Replanning](#12-weekly-execution-and-replanning)
- [13. Sources and Evidence](#13-sources-and-evidence)

## 1. Product Definition and Scope

### 1.1 Target customer

Start with beginner-to-intermediate electronic music producers who know approximately what they want to hear but spend too much time finding or programming a suitable sound. They should already use a DAW and want an editable instrument patch, rather than only an audio file.

The first useful sound families are **basses, leads, and plucks**. These overlap the current subtractive engine's strengths and make evaluation more manageable than a promise to reconstruct arbitrary instruments. Select the first supported platform from actual tester availability. The existing FL Studio workflow is a sensible starting host; its current use does not establish support for every operating system or DAW version.

The secondary customer is someone learning synthesis. Explanations and parameter highlighting can serve that audience after the sound-editing workflow is useful. Do not make a compulsory tutorial part of an experienced producer's normal flow.

### 1.2 Customer jobs

| Job | Example request | Successful outcome |
| --- | --- | --- |
| Find a starting sound | "A rounded bass with a short, punchy attack" | A playable patch that is useful in a musical phrase |
| Refine without losing good parts | "Keep the attack and tuning; make the body warmer" | Selected properties remain intact, with an audible useful change |
| Explore alternatives | "Give me three less aggressive versions" | Distinct, relevant alternatives that can be compared quickly |
| Approximate a reference | Select one dry synth note | Several useful editable patches, with honest matching limits |
| Understand a change | "Why does this sound more muted?" | Explanation grounded in actual settings and auditionable differences |
| Reuse work | Save/reopen a DAW project | The same instrument sound returns without network access |

### 1.3 Product promise

Test this positioning: **An editable sound-design assistant that helps you reach the sound you want while preserving the parts you already like.**

The demonstration should make that promise concrete: select a sound, lock its envelope and pitch, request a warmer variation, audition alternatives, apply one, play a short phrase, and undo. Later, start the same demonstration from a cropped audio reference.

Sell measurable time saved, musical usefulness, and retained control. Rust, tool calling, or MCP compatibility are implementation choices; they can support integrations but should not carry the main commercial claim.

### 1.4 Release scope

| Capability | Early editing beta | Reference-matching release | Later, evidence-dependent work |
| --- | --- | --- | --- |
| Stable synth and expressive MIDI | Required | Required | Advanced expression and MPE |
| Safe proposals, parameter/group locks, local undo | Required | Required | Measured semantic locks |
| Three alternative sound edits | Basic bounded workflow | Fully integrated with matching | More complex exploration |
| Factory preset browser | 40–60 curated patches | Expanded from observed demand | Community library/marketplace |
| Offline candidate audition | Required for comparison | Shared reference/candidate timeline | More performance phrases |
| Reference crop and pitch correction | Experimental if ready | Required | Multi-note and phrase references |
| Render-and-refine matcher | Prototype only; label accordingly | Required with evaluation evidence | Neural acceleration/surrogate models |
| Brightness/body/width macros | Curated basic mappings | Generated or selected useful mappings | Rich modulation/effect templates |
| Learning explanations | Simple change summaries | Optional parameter highlights and auditions | Guided courses and educator tools |
| AI providers | Existing direct/local options retained | Same, with capability checks | Optional managed cloud convenience |
| Platform distribution | One documented supported platform first | Expand after native verification | Additional formats/hosts |
| Full-track ML separation | Deferred | Deferred unless justified | Separate validated feature program |

Do not promise universal matching, perfect cloning, mixed-track instrument isolation, or compatibility with a host that has not been tested. An unavailable ML selector should be disabled or accurately explained while the existing DSP separation remains available under honest labels.

### 1.5 Early validation work

- [ ] Recruit five producers for discovery and early usability sessions.
- [ ] Ask each to demonstrate their current sound-finding/refinement process.
- [ ] Collect permitted reference clips and classify them by supported sound family.
- [ ] Record current time-to-result and where users abandon the process.
- [ ] Identify the first host/platform combination with enough available testers.
- [ ] Write five repeatable tasks for the alpha and beta.
- [ ] Confirm that users want editable patches, and whether they value editing alone or require reference matching.
- [ ] Record purchase interest as a hypothesis; validate it later with actual payment for delivered functionality.

## 2. Current Baseline and Relationship to the Refactor Plan

### 2.1 Implemented foundations

The reviewed project includes a 16-voice, three-oscillator subtractive synth with four oscillator shapes, oscillator tuning and unison controls, a multimode filter, separate amplitude/filter envelopes, velocity response, keyboard audition, and CLAP/VST3/standalone exports. AI assistance supports OpenRouter, Google AI Studio, and Ollama. Presets are versioned JSON snapshots. Audio Copy provides decoding, heuristic separation, preview playback, local patch approximation, and cloud parameter suggestions.

| Existing area | Current files | What the roadmap builds on |
| --- | --- | --- |
| Host plugin and processing | [src/lib.rs](../../src/lib.rs), [src/main.rs](../../src/main.rs) | Plugin identity, MIDI timing, initialization and live processing |
| Parameters | [src/params.rs](../../src/params.rs) | Stable host IDs, ranges, smoothing and nested groups |
| DSP | [src/dsp/voice.rs](../../src/dsp/voice.rs), [src/dsp/oscillator.rs](../../src/dsp/oscillator.rs), [src/dsp/filter.rs](../../src/dsp/filter.rs) | Existing render primitives and preallocated voice state |
| AI execution | [src/ai/llm.rs](../../src/ai/llm.rs), [src/ai/tools.rs](../../src/ai/tools.rs), [src/ai/bridge.rs](../../src/ai/bridge.rs) | Provider transport, tool schema and host-aware writes |
| Presets | [src/ai/preset.rs](../../src/ai/preset.rs) | Current schema-v2 capture, apply and storage |
| Reference workflow | [src/audio_copy/ui.rs](../../src/audio_copy/ui.rs), [src/audio_copy/analyze.rs](../../src/audio_copy/analyze.rs), [src/audio_copy/cloud.rs](../../src/audio_copy/cloud.rs) | Existing import and approximate patch-generation workflow |
| Audition | [src/audio_copy/playback.rs](../../src/audio_copy/playback.rs) | Existing published sample-buffer playback |
| Interface/settings | [src/ui/editor.rs](../../src/ui/editor.rs), [src/ui/settings.rs](../../src/ui/settings.rs) | Vizia composition and shared provider preferences |
| Verification/release | [TESTING.md](../TESTING.md), [.github/workflows/rust.yml](../../.github/workflows/rust.yml) | Regression coverage and initial bundle pipeline |

During the earlier review, the workspace test suite passed **86 tests: 70 library, 3 standalone, and 13 integration tests**. This is a historical engineering baseline, not evidence that future features work or that every DAW, GUI interaction, provider, and audio device has been verified. The review did not establish perceptual matching quality or release performance budgets.

### 2.2 Important gaps

- Current local matching uses basic spectral/envelope measurements and a largely fixed three-oscillator recipe. It does not fit settings against rendered output.
- Current cloud matching asks a multimodal model for parameter changes without evaluating the resulting sound.
- DSP separation uses harmonic/percussive masks and fixed frequency bands; its instrument-like labels are heuristic. The ML backend is a placeholder.
- Live output is duplicated mono; current unison does not create true stereo spread.
- Saw/square generation lacks bandlimiting, and expressive MIDI handling is limited.
- AI writes are queued directly against live parameters, without an isolated proposal/history workflow.
- Request cancellation and result identity need stronger ownership.
- Preview sample data/rate/playback state need coherent publication and verified reclamation.
- Preset discovery, provider onboarding, product metadata, and native release packaging need product-level treatment.

### 2.3 Relationship to the existing refactoring document

Read [REFACTOR_PLAN.md](REFACTOR_PLAN.md) before implementation. It describes behavior-preserving cleanup, lifecycle fixes, input validation, preview ownership, and consolidation of repeated implementation paths. This roadmap describes product evolution built on those foundations.

Use these rules when reconciling the two documents:

1. **Mechanical refactoring preserves current contracts.** Keep identities, current parameter IDs, serialization adapters, waveform behavior, existing provider support, and applicable established tests intact.
2. **Bug fixes have explicit behavioral regressions.** Stale job rejection, validation, persistence failures, and preview lifetime corrections are intentional fixes and need independent evidence.
3. **Product changes are separate work.** Proposal-only AI editing, stereo audio storage, different separation presentation, bandlimited oscillators, new MIDI expression, macros, and new matching algorithms intentionally change behavior. Do not hide them inside a cleanup commit.
4. **Compatibility must be specified at each boundary.** Changing the UI label or adding a control does not justify changing an existing automation ID. Changing sound processing may require an engine revision even if preset JSON still parses.
5. **Preserve the current working-tree additions.** Existing edits to README, provider configuration, AI, Audio Copy, and settings are part of the reviewed baseline. This plan does not authorize discarding them.

Avoid executing two alternative architecture rewrites from the documents independently. Combine shared lifecycle/preview/parameter-access work into one agreed implementation, then introduce staged proposals and product features on top.

### 2.4 Product identity and dependency decisions

- Preserve existing `VST3_CLASS_ID`, `CLAP_ID`, and parameter IDs while improving visible branding and support metadata. If there is a deliberate identity migration before a public beta, document its saved-project impact and test the migration path.
- Confirm the final product name and distribution details before spending on branding assets. ToneMorph is the working name used by the interface and this document.
- Inventory exact locked dependency licenses, bundled assets and source obligations. The package's MIT declaration does not override dependency licenses.
- Decide between compliant open-source commercial distribution and a verified permissive VST3 wrapper path. Estimate any wrapper migration independently; it is excluded from the ordinary milestone budget below.
- Evaluate dependency maintenance risk through a small compatibility spike. Keep a working framework unless a demonstrated requirement makes replacement necessary.

### 2.5 First reliability implementation — October 12, 2026

The starting revision was `579234f`, with a clean working tree. The existing
Google AI Studio, provider configuration, standalone configuration and UI additions
were already present and were preserved. No commits or publication were performed.
No `AGENTS.md` was present. The initial checks were: 86 tests passing (70 library,
3 standalone, 13 integration), Clippy completing with warnings, and formatting
failing. Four HTTP tests first encountered sandbox restrictions on localhost;
they passed with local mock-server access. No live provider calls were used.
Mechanical formatting was applied and captured separately before behavioral edits.
Final automated verification passed 131 tests (115 library, 3 standalone, 13
integration), formatting and Clippy (with warnings). Standalone CLI smoke passed;
a dummy-backend launch reached editor initialization, but visual interaction
could not be verified through the available UI automation.

| Packages | Implemented evidence | Remaining acceptance |
| --- | --- | --- |
| P03 | Independent original identity/43-ID checks retained; static nondefault v1/v2/unversioned presets, fixed normalized host gestures and six pre-change audio captures | Existing DAW-project recall in the supported host matrix |
| P04 | Ignored manifest keys removed; Windows linker moved to Cargo configuration; CI formatting, explicit locked release bundles and separate read-only verification/publishing jobs; native macOS bundle inspection | Windows native/cross build and clean-machine CLAP/VST3 loading |
| P05 | Coherent bounded commands, callback-owned position, preallocated SPSC queues, control-side reclamation, saturation/EOF/restart/rate/shutdown tests and fresh-thread allocation/deallocation guards | Actual DAW/device lifecycle and listening checks |
| P06–P07 | Root editor feature models and shared services, unique jobs/fresh tokens/source generations, checked command/result boundaries, off-thread local matching from the click-time preset; headless view reconstruction, reverse completion, cancel/restart and model destruction regressions | Visual tab switching and editor closure during native work |
| P08 | Shared bounded HTTP client, cancellable request/body deadlines and response cap; process-wide CPU/network/picker admission, stage cancellation and explicit clip/time limits | Sustained multi-instance CPU/memory and callback measurements; native picker remains synchronous until dismissed |
| P09 | Strict object/required-field/number/integer/enum/preset/envelope validation before side effects; historical valid aliases, numeric strings, integer rounding and preset fixtures retained | Provider-specific live smoke checks |
| P10 | Identified UI commands acknowledge queueing, bounded atomic readback distinguishes application/timeout/failure; dependent reads/saves wait or fail; deterministic simulated deferred-host write/read/save checks | CLAP/VST3 deferred edits, inactive processing and active automation in real hosts |

This is a reliability foundation toward the alpha, not completion of M1 or Gate A.
No proposals, locks, undo, new synthesis or advanced matching were added. See
[TESTING.md](../TESTING.md) for ownership, budgets, final verification and host limits.
P11 is recorded separately below. Keep the external acceptance checks above open
while continuing the remaining foundation work.

### 2.6 P11 — Canonical parameter access and compatibility adapters

**Implemented and automatically verified, October 12, 2026.** The starting tree at
`5c5569b` was clean and passed the existing 131 tests and formatting check. Existing
reliability, provider, configuration and UI work was retained; no commit or
publication was performed.

[parameter_access.rs](../../src/parameter_access.rs) now owns the ordered 43-entry
control catalogue, concrete IDs/values/host references, strict parsing and aliases,
one-shot gestures and direct unmodulated readback. Oscillator and ADSR helpers
resolve the repeated groups. Host definitions in `params.rs` remain authoritative
for IDs, groups, ranges, defaults, smoothing and conversions; canonical enum IDs
come from the host enum definitions. String/JSON access stays outside DSP.

The preset adapter keeps the explicit flat DTO and historical missing-field/schema
handling, with one field-to-catalogue list shared by capture and complete writes.
Tool descriptions/names/choices/aliases/defaults and numeric bounds derive from the
catalogue and actual host parameters. GUI octave and enum actions use the neutral
one-shot helper; continuous knob gestures retain their existing implementation.
Queued payloads expose read-only raw inputs alongside their typed values, and P10
still revalidates every batch member at the identified mutation boundary.

Two separately specified corrections accompany the extraction:

- Queued preset batches now follow the historical direct-application order
  (oscillators, filter, amp envelope, filter envelope) instead of alphabetical
  JSON-map order. Tests compare the complete ordered gestures on both routes.
- Representable `i32` extremes are clamped to actual integer host bounds before
  normalization, avoiding the host library's intermediate subtraction overflow.
  All six integer controls are checked through numbers, integer strings and typed
  input; existing rounding and rejected-overflow behavior are retained.

**Evidence:** 13 additional regressions cover the independent original 43-name/ID
contract, ranges/defaults/groups/units/smoothing/conversions, all-field nondefault
capture/read/write/readback, alias metadata, whole-preset order and tool metadata.
Unchanged historical preset/gesture fixtures, six pre-change audio captures and
callback guards pass. `cargo fmt --all -- --check` and `git diff --check` passed;
`cargo test --workspace --locked` passed **144 tests** (128 library, 3 standalone,
13 integration); `cargo clippy --workspace --all-targets --locked` completed with
existing warnings. No live provider calls were made.

P11's automated compatibility gate is complete. Real DAW-project recall, automation,
visual GUI interactions and the earlier external release/load/performance checks
remain open; application confirmation retains the limitations in
[TESTING.md](../TESTING.md). The next ready package is **P12 — shared AI transport and
tool-round execution**. Proposal UI, locks, undo, new synthesis and advanced matching
remain later work.

## 3. Delivery Milestones and Part-Time Budget

### 3.1 Planning assumptions

The budget assumes approximately 10 productive hours per week, familiarity with the project, no full framework rewrite, and access to testers on the initial supported platform. Time spent on tests, documentation, user sessions, content curation, packaging and feedback belongs inside the budget. It is not free work outside the coding estimate.

These ranges are estimates, not deadlines. A solo developer cannot implement several major tracks simultaneously. User feedback, external host testing and content collection can overlap periods of waiting, but engineering capacity remains one person.

| Stage | Effort range | Weeks at 10 hours/week | Concrete milestone | Decision gate |
| --- | ---: | ---: | --- | --- |
| M0 — Product and licensing | 10–20 h | 1–2 | Supported scope, initial testers, compliant distribution decision | Clear customer problem and feasible distribution path |
| M1 — Safe editing alpha | 60–100 h | 6–10 | Identified jobs, drafts, validation, locks, diff and local undo | No stale mutation; users understand and control edits |
| M2 — Instrument and library | 80–140 h | 8–14 | Audio improvements, shared render path, expression, basic macros and browser | Stable sound, recall and useful factory content |
| M3 — Initial release and trial | 40–70 h | 4–7 | Native package for first platform, onboarding, 10–20 tester trial | Install/use success and evidence of repeated value |
| M4 — Reference workspace | 70–120 h | 7–12 | Stereo import, crop/pitch/gate controls, retrieval candidates and coherent A/B | Useful comparison and corrections without live mutation |
| M5 — Refined matching | 100–180 h | 10–18 | Bounded render-and-refine search and held-out evaluation | Better useful results than heuristic/retrieval baselines |
| M6 — Broader product | 40–80 h | 4–8 | Improved macros, learning mode, content and selective platform expansion | Additions improve observed paid-user workflows |
| **Total** | **400–710 h** | **40–71** | Full proposed scope | Re-estimate after each gate |

This corresponds to roughly **4–8 months for an initial editing beta**, and **9–17 months for the broader scope**, depending on feedback and technical findings. Intensive customer support, a VST3 binding migration, AU support, a managed cloud service, or a major synthesis-method expansion needs a separate budget.

### 3.2 Sequencing and dependencies

```mermaid
flowchart TD
    M0[Product scope and licensing] --> M1[Safe job and patch editing foundations]
    M1 --> M2[Shared renderer and instrument quality]
    M1 --> LIB[Preset repository and early user sessions]
    M2 --> M3[Editing beta and supported native package]
    LIB --> M3
    M2 --> M4[Reference selection and audition workspace]
    M4 --> M5[Measured matching and refinement]
    M3 --> FEEDBACK[Use and payment evidence]
    FEEDBACK --> M6[Selected learning and performance additions]
    M5 --> M6
```

The diagram shows dependencies, not additional developer capacity. Work on one engineering milestone at a time. Build a rough reference experiment early enough to expose matching risk, but do not let that experiment bypass request identity, offline engine isolation, or compatibility requirements.

### 3.3 Milestone evidence

Every milestone should leave a small evidence package:

- A working demonstration on the supported environment.
- Relevant automated regressions and manual verification notes.
- Measured limitations and known unresolved issues.
- Before/after audio examples for deliberate DSP changes.
- User-session observations when the milestone changes a workflow.
- Updated effort remaining, including work removed from scope.

At M3, decide whether to charge for the current product or continue as a free alpha. At M5, decide whether the matcher is ready for a stronger public promise, needs more engineering, or should remain an approximation feature.

## 4. Architecture and Data Ownership

### 4.1 Design principles

1. **The host's real parameters remain authoritative for the live instrument.** An isolated draft is a proposed alternative, not a second mutable source of live truth.
2. **A worker returns data, not unrestricted live side effects.** Every result carries identity and validation context.
3. **The plugin and matcher use the same synthesis implementation.** Offline rendering must include the actual output chain and sound-affecting metadata.
4. **Audition is separate from acceptance.** Previewing candidates must not overwrite saved state, create automation or pollute undo history.
5. **Saved projects reproduce sound offline.** Credentials, accounts, reference files and external preset paths cannot be prerequisites for playing a saved patch.
6. **Audio-thread ownership is explicit.** Allocation-free reads alone do not prove safe destruction or bounded resource use.
7. **Metrics guide new capabilities.** New synthesis methods, ML separation and managed services enter the backlog when observed failures or demand justify them.

### 4.2 Proposed module responsibilities

The following is a proposed organization, not a list of existing files. Keep the current package and add focused modules only where they clarify ownership.

```text
src/
  patch/       typed snapshots, catalog, validation, diffs, proposals, history
  ai/          provider configuration, identified jobs, runner, draft tool executor
  dsp/         shared engine, frames, voices, oscillators, envelopes, filter, modulation
  render/      offline note schedules, deterministic renders, audition preparation
  audio_copy/  decode, reference selection, separation adapters, matching UI
  matching/    descriptors, seed index, comparison objective, search, evaluation hooks
  presets/     repository, metadata, migrations, library index and preview cache
  ui/          stable feature models, views, settings and reusable controls
```

Do not create all directories immediately. Introduce each boundary when a concrete milestone needs it, and retain adapters to existing storage/tool formats during migration.

### 4.3 Data domains

| Domain | Contains | Owner and persistence |
| --- | --- | --- |
| Live instrument | Host parameters and sound-affecting routing/version metadata | Plugin state; saved by the DAW |
| Patch proposal | Starting snapshot, candidate, changes, locks, source/job identity | Worker/editor lifetime; accepted only through coordinator |
| Sound preset | Full settings, macro/expression routes, versions, stable identity and metadata | Preset repository; exportable |
| Library organization | Favorites, collections, search index, cached audition descriptors | Local user data; not required for sound recall |
| Reference session | Imported audio, selected crop, pitch/gate corrections, candidates | Transient by default; optional explicit save later |
| Application settings | Provider preferences, model selection, browser/UI preferences | Per-user storage outside host projects |
| Credentials | Provider keys or future service tokens | OS credential storage; excluded from presets/projects/diagnostics |
| Undo history | Before/after snapshots, touched values and action descriptions | Bounded local editing history; optional persistence only if justified |
| Evaluation fixtures | Owned/licensed references, known render specs and listener outcomes | Developer/test assets with provenance |

### 4.4 Proposed contracts

Keep initial types concrete. A minimal model might include:

```text
PatchState       = typed oscillator/filter/envelope/output values + sound metadata
PatchDelta       = changed parameter IDs with before/after values
PatchProposal    = job ID + base snapshot + candidate + locks + description
JobContext       = unique ID + fresh cancellation + source generation + budget
RenderSpec       = pitch + velocity + note schedule + sample rate + seed + revision
PreviewClip      = immutable audio + sample rate + channels + generation
MatchResult      = candidate patches + renders + metrics + input-quality status
PresetDocument   = stable ID + metadata + versions + complete sound snapshot
```

Canonical parameter lookup and validation belong on the control side. The DSP receives typed numeric frames and preallocated routing data, never strings, JSON objects, file handles, network clients or general-purpose reflection.

### 4.5 Patch application boundaries

An accepted proposal is one **logical product action**. The coordinator validates the entire candidate, rechecks locks and baseline conflicts, records history, and emits changed host parameters through the existing gesture path. It must distinguish successful event delivery from confirmed observable application.

Multiple parameter events are not a cross-host atomic transaction. Do not guarantee that the DAW observes no intermediate states or records exactly one undo operation. If seamless whole-patch transitions become necessary, design and verify an explicit audio-engine crossfade/commit mechanism as additional work.

Use immutable snapshot saving and bounded application confirmation where required. Do not immediately recapture a mixture of pending and applied values and call it a successfully saved candidate. Sound editing during active automation needs documented behavior and real-host verification.

### 4.6 Persistence and compatibility rules

- Keep existing parameter IDs and meaningful legacy value conversion stable.
- Preserve current flat preset formats through explicit adapters and migrations.
- New expression/macro controls default to neutral for old patches.
- Store macro routing, engine revision and other sound-affecting nonparameter data in host state.
- Separate serialization version from engine sound revision.
- Include sound revision and routing in render/cache fingerprints.
- Report unsupported future versions clearly.
- Keep secrets, provider responses and raw reference audio out of project/preset serialization by default.
- Define atomic file replacement, error recovery and external-config-edit behavior before changing persistence.

## 5. Safe Editing and Shared Engine Foundations

The editing, matching, audition and playable-patch features should share one dependable foundation. Complete the relevant work in [REFACTOR_PLAN.md](REFACTOR_PLAN.md) before building product behavior on top of it. That plan preserves the current 43 host parameters, plugin identity, saved formats, synthesis, provider support and normal tool behavior while fixing ownership and correctness defects.

Keep two review tracks explicit. **Foundation refactoring** includes identified jobs, stable models, parameter adapters, confirmed tool outcomes, reliable persistence and callback-safe preview ownership. **Product changes** include proposal-based editing, candidate auditions, history, locks, macros, improved synthesis and richer presets. A structural extraction must not quietly change sound, preset interpretation or tool semantics. Each deliberate change needs its own specification, compatibility decision and acceptance evidence.

### 5.1 Ownership and Proposed Modules

Retain the existing application/library package and `xtask`; new subcrates are unnecessary for this work. Shared `SineParams` remains authoritative for live host parameters. Snapshots represent proposed or saved sounds; they must not become another authoritative store that competes with host automation.

The following modules and types are **proposed**, not existing implementations. Introduce only the boundaries needed for the current milestone.

| Proposed boundary | Suggested types | Responsibility |
| --- | --- | --- |
| `src/patch/registry.rs` | `ParameterId`, typed values, validation outcomes | Host-independent canonical names, aliases, units and validation |
| Neutral parameter-access adapter, extracted from `src/ai/bridge.rs` when useful | Host mapping and gesture outcomes | Convert validated control-side changes into existing host gestures |
| `src/patch/state.rs` | `PatchState`, oscillator/filter/envelope values | Host-independent immutable sound snapshots |
| `src/patch/proposal.rs` | `PatchProposal`, `PatchDelta`, `LockSet` | Candidate identity, baseline, changes and enforced constraints |
| `src/patch/history.rs` | `PatchHistory`, `HistoryEntry` | Bounded local undo/redo and conflict information |
| `src/ai/jobs.rs` | `JobId`, `ClipGeneration`, operation state | Cancellation, stale-result rejection and worker ownership |
| `src/dsp/engine.rs` | `SynthEngine`, plain frame/control values | Voice pool, note handling, mixing and output processing |
| `src/render/offline.rs` | `RenderRequest`, `RenderedCandidate` | Deterministic candidate rendering outside the callback |
| `src/storage` helpers | Versioned preset adapters and atomic writer | Migration and reliable configuration/preset persistence |

Build concrete conversion functions between these boundaries. Keep runtime string lookup, JSON parsing and allocation outside DSP. Preserve separate AI feature payloads while sharing transport, cancellation and command mechanics, as specified by R3–R6 of the refactor plan.

### 5.2 Strict Validation and Compatibility Adapters

Consolidate the mappings currently repeated in [params.rs](../../src/params.rs), [bridge.rs](../../src/ai/bridge.rs), [tools.rs](../../src/ai/tools.rs) and [preset.rs](../../src/ai/preset.rs). The catalog should identify each canonical parameter, accepted alias, type, unit, range and host pointer adapter. Derive range descriptions from definitions where practical; retain independent contract fixtures so implementation and expected results are not generated from the same potentially incorrect catalog.

Validate a complete command or candidate before its first side effect. Reject unknown names, unknown enum labels, nonfinite floats, overflow, missing required fields and malformed argument JSON. Preserve accepted aliases, numeric strings and existing numeric integer-rounding behavior, using checked conversions. Preserve documented clamping behavior for legacy control/preset adapters; generated candidates should receive explicit validation outcomes rather than relying on silent host normalization.

The current enum parsers silently select defaults for unknown strings. Reject invalid tool input as the separately documented correction already called for by R3. Isolate any required legacy-preset fallback in the preset adapter rather than making it the general parser. Keep all flat serialized preset keys, missing-field defaults and schema-version handling during refactoring. A later richer preset format needs an explicit migration path.

Add validation for new macro routes: known destinations, finite amounts, supported curve types and bounded route counts. Compile routes into fixed-size DSP controls before publication. Do not permit JSON, provider output or user-edited files to create arbitrary work inside the audio callback.

### 5.3 Identified Jobs, Shared Workers and Stable Feature Models

The chat and Audio Copy panels currently reuse cancellation flags and receive untagged completions; their models are also constructed inside disposable views. Implement R2 before adding longer matching and rendering jobs. Initialize chat, Audio Copy and their service dependencies at a stable editor scope. Tabs bind to existing models and retain transcript, input, clip, stems and progress when hidden.

Each operation receives a fresh cancellation token and monotonically increasing `JobId`. Work derived from audio also carries `ClipGeneration`. Progress, errors, results and parameter commands include both identities where relevant. Validate identity at the mutation boundary as well as the presentation boundary. A late error must not clear a newer job's busy state, and a late proposal must not replace candidates for another clip.

Use one shared HTTP client/runtime and bounded CPU workers. Serialize or tightly limit expensive separation, optimization and audition renders; provide a defined queue-full response. Cancel on Stop, Clear, replacement of the reference, superseding work and editor closure. Use explicit connect/request/body-read timeouts. Check cancellation between bounded CPU stages and optimization iterations. Dropping a future alone does not stop a blocking CPU task.

Stop prevents future dispatch and rejects obsolete results; it does not retract host gestures already queued. Preserve eight chat rounds, six Audio Copy rounds, provider settings and opaque echoed tool-call metadata during runner consolidation. Test transport with local mock responses; this implementation phase requires no live provider requests.

### 5.4 Isolated Proposal Execution and Accurate Commit Outcomes

After foundational tool ordering is fixed, add a separately reviewed proposal execution mode. Today [tools.rs](../../src/ai/tools.rs) emits live parameter events while later tools read current atomics. The refactor must first distinguish queued delivery from confirmed host-observable application; a UI delivery acknowledgement alone is insufficient.

For the new mode, capture the starting patch and execute model edits against an isolated working `PatchState`. Candidate-scoped reads return that working state, and loading a preset replaces the candidate rather than the live instrument. Specify these changed tool semantics explicitly in the executor contract and prompt; preserve the existing tool vocabulary through a compatibility adapter where possible. Disk-saving requests should become explicit save intents or save an identified immutable candidate through the product workflow, never an accidental mixed live snapshot.

A proposed `PatchProposal` should contain job identity, starting snapshot, candidate snapshot, exact delta, locks, source/reference identity and a short explanation. Return it to the UI coordinator for validation and audition. Do not give workers unrestricted access to live parameter mutation.

On acceptance, recheck job identity, locks and relevant baseline values. If the live patch changed during generation, preserve unrelated edits; mark overlapping edits as a conflict and offer regeneration or an explicit restore action. Emit only validated changed parameters through the existing host-aware route. Confirm application through supported notifications/readback, with bounded waiting and clear pending/failure outcomes. Record actual accepted results; do not report a complete commit merely because event submission succeeded.

### 5.5 Locks, Local History and DAW Automation Limits

Start with parameter and group locks: amplitude envelope, oscillator tuning, filter settings and individual controls. Enforce locks in proposal construction and again at acceptance. AI instructions can explain a lock, but cannot enforce it. “Preserve attack character” is later measured-audio work: unchanged envelope knobs alone do not preserve the attack when oscillators and filtering change.

Maintain a bounded history, initially about 50 entries, containing before/after snapshots, touched parameters, action source, description and reference/candidate identifiers. Accepting a candidate creates one local entry; auditioning it creates none. Undo/redo use the same host bridge. Redo is invalidated by a new accepted branch.

Define conflict behavior before implementing buttons. Immediate Undo restores the last sound edit. If a later manual or automated edit changed one of its touched fields, preserve that newer field and explain the partial restoration; offer a distinct “Restore previous patch” action for intentional full restoration. Recheck at execution, and do not claim these checks are an atomic compare-and-swap with the DAW.

Begin/Set/End gestures for multiple parameters remain sequential. A logical local history entry is not an atomic host transaction and does not guarantee one DAW undo step. Automation may change values while an edit is applied. Characterize behavior in supported hosts and name the local feature accordingly. Seamless full-patch crossfading would require a separate engine/host design; it is not supplied by collecting `RawParamEvent`s into a batch.

### 5.6 Real-Time Preview Ownership and Candidate Auditions

Implement the ownership correction in R1 before extending [playback.rs](../../src/audio_copy/playback.rs). Its samples, sample rate, cursor and play state are currently published separately. The refactor plan also records an isolated ArcSwap experiment demonstrating possible first-reader allocation and buffer-replacement deallocation; that is evidence about the mechanism, not a measured DAW failure.

Publish samples, sample rate, channel count, generation and playback intent through a coherent preallocated handoff. The callback owns its cursor and consumes bounded commands at a defined boundary. Return retired buffers to a non-audio owner for destruction. Define command/retirement queue saturation behavior: retain ownership or defer replacement; never free the final large buffer owner in the callback as a fallback.

Preserve current preview gain and nearest-sample resampling while fixing ownership. Better resampling, exclusive audition routing, loudness compensation and switching crossfades are subsequent product changes with audio comparisons.

For candidate audition, render immutable buffers in workers. Synchronize the reference and candidates to the same start and note timeline; switch with short fades and common controls. Apply loudness compensation to preview playback rather than rewriting patch gains. Suppress unintended simultaneous keyboard/host-note audition in the comparison workflow through a specified routing policy. Bound crop duration, candidate count, render queue and buffer memory; include a clear cancellation/replacement policy.

### 5.7 Shared Engine Extraction and Rendering Parity

[voice.rs](../../src/dsp/voice.rs) already contains reusable synthesis, but [lib.rs](../../src/lib.rs) owns voice orchestration, MIDI timing, output saturation and audition integration. Extract a host-independent engine containing the preallocated voice pool, note handling, reset, sample-rate behavior and common output stage. Leave plugin lifecycle and host buffers in the NIH-plug adapter.

Make frame construction an explicit adapter. The host source advances each smoother exactly once per sample; voices share the result. Preserve oscillator summation order, sample-offset events, voice stealing, velocity, unison control timing and keyboard/host-note independence during extraction. Do not rewrite oscillator/filter algorithms while moving ownership.

The offline renderer constructs a fresh engine for each candidate, applies a validated snapshot, resets deterministically and renders a fixed note-on/off sequence. Include patch, phrase, sample rate, engine version and seed in cache identity. Matching must render through this exact engine, not a simplified second synthesizer. Keep analysis, optimization, encoding and buffer creation in workers.

First require parity for stationary patches after equivalent smoothing initialization. If evolving parameter automation is rendered later, share or reproduce the same smoothing and control-boundary semantics; static frame construction alone cannot establish transition parity. Compare host and offline output across sample rates, note pitches, release durations, block sizes and nondefault patches.

### 5.8 Audio Improvements and Sound-Version Policy

After extraction passes parity checks, review bandlimited saw/square oscillators, stereo unison, pitch bend, sustain, voice transitions and expression routing as deliberate sound changes. New effects, modulation and improved resampling likewise belong to product work. Measure CPU cost and audible benefit independently of the structural cleanup.

Choose a sound-compatibility policy before changing algorithms. Record an engine/sound version in new presets and project metadata. Either retain a legacy rendering mode for old sounds or document a deliberate migration with before/after examples. Metadata alone does not preserve audio; maintaining two modes has real test and maintenance cost. Avoid automatic conversion that alters old sessions silently.

Keep plugin identifiers and all existing parameter IDs stable when rebranding. New expression/macros/routes default to neutral, and project state stores everything required to reproduce them offline. Keep provider credentials, running jobs and uploaded buffers outside sound presets and DAW state. Test reopening existing projects as well as importing JSON presets: these are separate compatibility surfaces.

### 5.9 Acceptance Tests and Delivery Gates

Use independent fixtures and deterministic barriers, not arbitrary sleeps. Each defect fix gets a regression demonstrating the failure; each structural change runs the same sound/state fixtures before and after.

- [ ] Stop A, start B, then deliver A's progress, failure and result: A cannot alter sound, transcript, candidates or B's operation state.
- [ ] New upload during separation/matching rejects the previous clip's completion; tab changes retain valid work; closing the editor prevents further commands.
- [ ] Malformed/nonfinite/overflow/unknown input emits no partial gesture or accidental disk write; valid aliases and legacy numeric behavior remain supported.
- [x] All 43 parameters retain independent expected IDs, mappings, ranges, defaults and serialized names. (P11 automated compatibility evidence; real-host recall remains open.)
- [ ] Direct tool write/read/save confirms actual application or reports a bounded unresolved outcome; proposal generation never changes live parameters.
- [ ] Locks survive adversarial model output; overlapping live edits are detected; history preserves newer edits under the specified conflict policy.
- [ ] Preset fixtures and old DAW sessions load; richer state and neutral routes survive save/reopen without AI connectivity.
- [ ] Fresh-thread playback, replacement near EOF, rapid Play/Stop/Play, sample-rate changes and full queues allocate/deallocate nothing in the callback.
- [ ] Extracted engine preserves baseline audio, MIDI offsets, reset, polyphony and smoother advancement; offline stationary rendering matches it.
- [ ] Maximum voice/unison load, automation and candidate switching meet measured callback deadlines on declared test hardware.

**Deliverable gate A:** reviewed foundation fixes, stable ownership diagram, passing compatibility/concurrency tests and host smoke evidence. **Gate B:** isolated proposals, accurate acceptance, locks and local history with documented DAW limits. **Gate C:** shared deterministic rendering and safe three-candidate audition. **Gate D:** separately accepted audio upgrades, sound-version policy and migration evidence. These gates allow matching and browser work to proceed against stable contracts without mixing product changes into behavior-preserving refactoring.

## 6. Reference-to-Patch Implementation

### 6.1 Outcome, scope, and compatibility boundary

The first reference-matching release should turn **one isolated bass, lead, or pluck note into three editable, playable starting patches**. The earlier editing beta tests controlled refinement without depending on a mature matcher. In the reference workflow, the user selects a note, corrects pitch or timing if necessary, hears synchronized comparisons, and chooses a candidate. Success means reducing the work needed to find a useful sound. It does not require reproducing the reference's original settings, and identical settings may not even exist in this engine.

The current [local matcher](../../src/audio_copy/analyze.rs) is a useful fallback and seed generator. It chooses settings from a loud-region FFT and an RMS envelope, but it never renders the proposed patch to assess its sound. One minus spectral flatness is labeled harmonicity, although it does not reliably distinguish all periodic and noisy sources. The current release estimate depends on remaining clip padding rather than a known note-off. These are intentional algorithm improvements to address after the structural work.

Follow [REFACTOR_PLAN.md](REFACTOR_PLAN.md) first: R1 establishes safe preview ownership, R2 establishes job identities and cancellation, R3/R4 establish validated parameter commands, and R7 moves analysis off the UI thread. Preserve current mono decoding, preview gain/resampling, local-match inheritance of untouched parameters, flat preset fields, host IDs, synthesis behavior, and saved-data defaults during those refactors. Add stereo preparation, new matching, improved resampling, and oscillator-quality changes in separate changes with independent acceptance criteria. Do not combine a mechanical engine extraction with an audible algorithm change.

The current uncommitted provider additions remain part of the implementation baseline. Saved host automation and presets must continue to load. Decide how later audible engine improvements affect existing sessions before shipping them: explicitly version processing behavior, offer a compatibility mode where justified, or document an intentional sound change. An engine-version cache key alone does not preserve old project sound.

### 6.2 Reference preparation and uncertain observations

Extend [decode.rs](../../src/audio_copy/decode.rs) with a prepared-reference path that retains original channels. Keep the existing mono decode behavior available until callers migrate deliberately. Preserve enabled formats and the existing 30-second ingest limit; use a substantially shorter selection for fitting. An initial matching selection of approximately 0.5–4 seconds is a reasonable prototype constraint, with longer tails subject to a separate budget.

Build a waveform selector that suggests one note and lets the user change start, end, onset, pitch, and held duration. Preserve original stereo for audition and derive a mono analysis view separately. Check channel energies and correlation; simple averaging can cancel wide material. Keep preparation gains and channel policy in job metadata so comparisons are reproducible.

Preparation should:

- Detect silence, clipping, incomplete attacks, multiple onsets, overlapping pitches, unstable pitch, and long reverberant tails.
- Estimate onset using energy and spectral change, then permit correction without re-uploading.
- Estimate fundamental pitch across several stable frames, report a plausible note/cents value, and permit manual entry. A YIN-style estimator is a practical starting point for periodic single notes; evaluate octave errors and detuned unison explicitly. [Original YIN research](https://pubmed.ncbi.nlm.nih.gov/12002874/)
- Suggest a note-off marker conservatively. A fading sample does not uniquely reveal when the original player released the key. If timing is ambiguous, fit observed attack/decay/held behavior and mark release provisional.
- Recognize cropped or effect-heavy references and provide a concrete next action, such as selecting a cleaner note or matching the main tone with approximate space.

Keep estimated pitch and gate separate from patch tuning. Render at the reference's measured frequency while saving an instrument with ordinary MIDI pitch relationships. A pitch-estimation error must not silently become an oscillator octave offset. When pitch is uncertain, compare a bounded set of hypotheses or ask for correction through the waveform controls.

**Acceptance:** silence produces an actionable result; invalid samples produce no patch mutation; a clean-note fixture set meets defined onset and pitch tolerances; users can correct every suggested marker; uncertain note-off is visible. Set numerical tolerances after the preparation spike, with bass and lead results reported separately.

### 6.3 Shared deterministic renderer

Extract a renderer from [voice.rs](../../src/dsp/voice.rs) and [lib.rs](../../src/lib.rs), preserving summation order, oscillator behavior, smoother advancement, note-event timing, filter state, envelopes, velocity, and final `tanh() * 0.5` processing. The offline worker must render the complete chain the user hears. Otherwise the optimizer will find settings for a different instrument.

Introduce typed validated patch values independent of live GUI/host parameter objects. Keep [PresetData](../../src/ai/preset.rs) as a compatibility adapter rather than forcing saved JSON to adopt an internal DSP representation. Avoid string lookup inside rendering. Reset voice/filter/envelope state explicitly, schedule note-on/off at exact frames, and specify oscillator reset/randomness policy. Any future noise or random modulation must accept a deterministic seed for evaluation.

Illustrative contracts, to finalize after R3/R4:

```rust
struct RenderSpec {
    sample_rate: u32,
    frequency_hz: f32,
    velocity: f32,
    note_on_frame: usize,
    note_off_frame: Option<usize>,
    total_frames: usize,
    seed: u64,
}

struct MatchRequest {
    job_id: JobId,
    reference: PreparedReference,
    base_patch: ValidatedPatch,
    constraints: PatchConstraints,
    budget: MatchBudget,
}
```

These are proposed internal types, not new public or preset schemas. Plug-in and offline adapters should share the engine while retaining different scheduling and ownership responsibilities. Offline static patch construction must not advance the live instrument's smoothers or touch its active voices.

Cache keys include validated patch values, engine algorithm/version, render specification, channel policy, and feature-extractor version. Persist retrieval indexes with corresponding version metadata and rebuild them after audible engine changes. Exclude credentials and reference filenames from unnecessary logs/cache identifiers; define bounded storage and eviction.

**Acceptance:** offline/static plug-in outputs agree within an explicit tolerance on the same build; repeated fixed-seed renders agree; block-size changes preserve timing; sample-rate fixtures remain finite; no worker candidate changes live parameters. Establish the comparison tolerance from independent fixtures before refactoring, and retain tests for all existing compatibility requirements.

### 6.4 Retrieval baseline and bounded search

Ship retrieval before complex optimization. Render curated patches at representative registers and note durations, extract descriptors, and find nearby starting patches. Include the current heuristic result and the user's current patch as additional seeds where useful. A strong preset baseline both delivers early value and reveals whether optimization earns its latency.

Account for pitch and duration in retrieval; filter response and register affect timbre. Start with a small curated library and generated combinations that cover existing engine capabilities. Avoid treating a near-duplicate library as broad coverage.

Then refine the best seeds with a bounded derivative-free process. Enumerate discrete decisions such as waveform, octave, filter mode, and unison count. Search continuous settings in controlled groups: oscillator balances, filter cutoff/resonance, amplitude envelope, filter-envelope amount/timing, and modest detune. Begin with coordinate or pattern search that is easy to inspect; introduce a more sophisticated optimizer only if it wins under the same budget.

Normalize search coordinates appropriately: log space for cutoff and time constants, documented usable scales for detune/gain, and valid enum/integer sets for discrete controls. Reduce redundant dimensions; simultaneously fitting several equivalent gain controls creates avoidable ambiguity. Apply the same locks and musical constraints used by controlled editing. Preserve a best-so-far candidate at every stage.

```text
prepare reference -> extract cached target features
retrieve seeds + heuristic fallback
render and score each seed
refine promising topologies until deadline/cancellation
retain quality and diversity -> cache audition renders
publish results for this job only
```

Job budgets include wall time, render count, allowed dimensions, memory, and cancellation. Tag progress/results with both job and clip generation. Late results cannot clear a newer job's status or apply a patch. The user may keep completed candidates when refinement stops.

**Acceptance:** retrieval produces a valid playable fallback; refinement outperforms or equals its own seed under the objective; no candidate violates bounds/locks; repeated runs are reproducible under a fixed seed and deterministic render-count budget; wall-clock-limited runs may complete different amounts of search under different machine loads; stopped jobs never mutate the live patch. Listener improvement over retrieval is a separate release gate.

### 6.5 Comparison objective and normalization

Use magnitude spectra at several time/frequency resolutions, log magnitude with a documented noise floor, an RMS-envelope trajectory, and pitch error where the pitch estimate is trustworthy. Compare attack, held region, and release separately so a long loud sustain does not hide an important transient. Penalize unnecessary complexity or unstable/extreme settings modestly; musical usefulness remains a listening outcome.

Use one bounded gain alignment over the active reference region. Do not normalize each frame independently, which would erase the envelope differences the matcher needs to preserve. Mask true silence and retain original-level audio separately for audition. Align onset within a small documented range; unrestricted shifting or time warping can conceal poor attacks or releases. Exclude unobserved release from a confident release score.

Do not use raw waveform error as the main objective: initial phase can differ while perceived timbre remains similar. Multi-scale spectral comparison is a useful starting point, not a guarantee of perceptual quality. The DDSP research motivates this approach, while subsequent work examines its limitations. The proposed weighting and region policy are engineering hypotheses to tune through held-out listening. [DDSP paper](https://arxiv.org/html/2001.04643), [Multi-Scale Spectral Loss Revisited](https://www.audiolabs-erlangen.de/content/05_fau/professor/00_mueller/03_publications/2023_SchwaerM_MultiScaleSpecLoss_IEEE-SPL.pdf)

Cache target transforms and FFT plans outside real-time processing. Begin with existing Rust FFT infrastructure; avoid a large ML runtime dependency merely to implement the first objective. Add stereo descriptors, noise measures, and modulation trajectories only when controlled experiments demonstrate value.

### 6.6 Distinct candidates and coherent audition

Return three meaningfully different usable candidates, preserving the closest candidate while selecting additional options that offer different body, attack, or movement. Choose diversity using descriptors and settings, then validate it with listening. Three near-identical local minima are a weak demonstration. Label differences only when measured or supported by the audible result.

Build on the R1 ownership fix in [playback.rs](../../src/audio_copy/playback.rs). Pre-render reference and candidate buffers at the same audition sample rate, onset, duration, and transport position. Publish commands through the preallocated handoff; the audio callback owns its cursor. Return retired ownership to a non-audio thread. Do not assume replacing an ArcSwap buffer provides allocation/deallocation safety; REFACTOR_PLAN.md documents the gap.

Add a click-free short crossfade, bounded active-region loudness matching, headroom, looping, restart, and immediate stop. A/B should switch sources, rather than sum the reference over a live instrument. Preserve stereo reference playback and disclose limited generated width until stereo synthesis exists. Improve nearest-sample resampling in a separate behavior change after ownership is verified.

Provide two audition modes: synchronized source comparison for similarity and a short musical phrase for playability. Selecting a patch uses the validated host-aware apply/history path; browsing results does not commit them. Keep an obvious return to the previous patch.

**Acceptance:** rapid switching/restart/stop cannot corrupt transport; old EOF cannot stop a newer preview; no callback allocation/deallocation occurs on first use, replacement, retirement, or full queues; switching avoids clicks; candidate comparison level is consistent; selected patches play across several notes and velocities.

### 6.7 Evaluation, dataset rights, and honest confidence

Maintain three owned or explicitly licensed evaluation collections:

1. In-engine renders with known pitch, gate, and patch settings, including deliberately held-out topologies and parameter combinations.
2. External dry synth notes covering basses, leads, and plucks from different engines and recording sessions.
3. Failure cases: chords, dense mixes, clipping, detuned unison, missing attacks, heavy effects, unstable pitch, noise, and sounds outside current synthesis capabilities.

Record provenance and allowed uses. Do not assume a downloaded sample pack permits redistribution, model training, or public comparison examples. Keep any restricted evaluation audio outside distributable fixtures, and create an owned public fixture subset for reproducible tests.

Start with hundreds of curated reference examples and inexpensive synthetic renders; scale after evaluation is informative. Keep related patches, sessions, instruments, and variations together across development, calibration, and final-test splits. Randomly separating near-identical notes would inflate results. Freeze the final test set before tuning objective weights.

Compare against the current heuristic and nearest-preset retrieval under equal time and quality conditions. Measure preparation errors/correction rate, objective improvement, listener preference, usable-starting-patch rate, edits needed, time to usefulness, cross-note playability, latency, and memory. Report results by sound family and difficult-case cohort, including failures. Run blind, loudness-matched comparisons with randomized order and repeat checks; ask both similarity and practical usefulness.

Start confidence with categories such as **good starting point**, **partial match**, and **outside current scope**. Combine input quality, pitch uncertainty, score behavior, seed disagreement, and independently observed listening outcomes. Do not convert an optimizer distance into an accuracy percentage. If probabilities are introduced later, calibrate them on separate held-out outcomes and monitor calibration after engine changes.

### 6.8 Budgets, spikes, and delivery gates

Prototype targets are first previews within a few seconds and optional refinement in approximately 10–30 seconds on named supported hardware. These are unverified targets, not promises. Benchmark before selecting candidate counts. Cap decoded audio, cache storage, transformed features, and simultaneous workers. Schedule heavy work at low priority, with at most one matching job per instance initially and a shared process-wide concurrency budget for multiple instances. Test multiple plug-ins while the DAW runs small buffers; idle-instance speed is insufficient evidence.

Run four short spikes: renderer parity and throughput; crop/pitch/gate accuracy; retrieval-versus-search improvement under equal budgets; and preview ownership/stereo A/B under real-time constraints. Each spike should produce measurements and a continue/simplify/defer decision.

Delivery order:

- **Gate A:** compatibility refactors and safe ownership pass, with preserved audio/preset fixtures.
- **Gate B:** preparation, renderer, and retrieval produce an end-to-end usable workflow.
- **Gate C:** bounded refinement improves held-out listening results enough to justify its latency.
- **Gate D:** three-candidate A/B, history, cancellation, and multi-instance performance meet beta criteria.
- **Gate E:** producer trials demonstrate faster sound selection and repeated use.

Use the M4 and M5 budgets in Section 3: approximately 170–300 hours, or 17–30 weeks at ten hours per week, for the reference workspace and refined matching together. This assumes the earlier lifecycle and shared-renderer foundations are complete. Evaluation continues through producer trials. Re-estimate after the spikes. Bandlimited oscillators and stereo unison improve the engine's useful range; noise, modulation, and effects should follow evidence from failure cohorts. Neural prediction, differentiable surrogates, mixed-track matching, and real instrument separation remain later research until this workflow proves useful.

## 7. Presets, Performance Controls, and Learning

### 7.1 Delivery order and compatibility contract

At ten hours per week, distinguish the early editing alpha from the packaged paid beta. Alpha sessions can begin as soon as proposals, Apply/Discard, history and locks work, without waiting for a finished library or macros. The paid beta includes dependable save/load, a small browser, curated factory content and basic performance controls after patch transactions and host-state persistence are reliable. Build richer learning features from the same verified diffs and auditions later. Expanded modulation and effects follow observed demand.

The [refactoring plan](REFACTOR_PLAN.md#3-compatibility-requirements) preserves current sound, all 43 host parameter IDs, plugin identities, flat preset keys, configuration fields, provider behavior, and automation gestures. This roadmap introduces deliberate product extensions. Keep those extensions in separate changes with migrations and explicit acceptance criteria; do not silently include them in behavior-preserving cleanup. Preserve `CLAP_ID` and `VST3_CLASS_ID`, even while improving public branding. New macro IDs are additions, not replacements for existing automation.

### 7.2 Preset repository and saved-state design

The current [preset module](../../src/ai/preset.rs) already captures and applies a versioned sound snapshot. Retain its legacy reader and canonical parameter vocabulary. Introduce a `PresetRepository` boundary for enumeration, load/save, import/export, and migrations, rather than letting browser widgets manipulate files directly.

Add persistent identity and metadata: UUID, display name, author, description, tags, instrument category, factory/user origin, schema version, and engine version. Separate sound data from library organization. Sound data includes synthesis parameters, macro values and mappings, velocity/mod-wheel routes, and any settings that affect rendered output. Favorites, recent-use timestamps, and browser sorting belong in a local index. Optional provenance can record generator/matcher version and seed; provider credentials, uploaded audio, and private chat transcripts do not belong in presets.

Use a versioned metadata envelope around a compatible parameter payload, with an adapter that reads existing flat v1/v2 files. Decide whether export offers a legacy-compatible option where sound permits it. Reject unknown future schemas explicitly, preserve the original file during failed migration, and validate numeric values, enum names, route destinations, and limits before application. Test migrations with independent fixtures from each supported version. Do not generate expected fixtures from the same catalog used by implementation.

A DAW project must contain everything needed to reproduce its patch. It must reopen correctly after the user renames a preset, deletes its library file, moves to another computer, or disconnects the internet. Persist macro mappings and other audible state through the plugin's host-state mechanism. An external preset UUID or path can be descriptive metadata, but cannot be the only source of sound data. Keep credentials and global provider preferences outside host state, as [current configuration](../../src/ai/llm.rs) already does.

Factory content should be a read-only bank; saving an edited factory sound creates a user preset. Use atomic replacement, visible save errors, UUID-based identity, deterministic name-collision behavior, and recovery for corrupted files. Keep indexing and disk access away from the audio callback. A simple in-memory index backed by a local file is enough initially; a database or embedding service needs evidence that the library warrants it.

### 7.3 Browser and curated content

The first browser needs category/tag filters, keyword search, favorites, recent presets, save/rename, and import/export. Show when the current sound differs from its saved version. Define how loading another preset handles an edited patch, and make the previous sound recoverable through history. Audition must use the shared phrase/renderer path so preset browsing, candidate comparison, and learning previews remain consistent.

Start with keyword matching over names, descriptions, and tags. Natural-language searches such as “short soft pluck” can become local structured filters. Semantic search is a later enhancement; basic browsing must work without a provider account or network connection.

For the broader paid beta, target **40–60 carefully curated presets**, predominantly basses, leads, and plucks. A smaller first editing-beta library is acceptable if every preset is useful. Cover contrasting roles within each family instead of padding the count with minor variations. Record author and source rights for factory content and evaluation references.

Each preset needs a repeatable content check: play at low/middle/high pitches; vary velocity; play a chord where appropriate; test mod wheel and every macro at endpoints and intermediate positions; check release/tails, output level, clipping, stereo/mono behavior, and worst-case CPU. Ensure macros are labeled by their audible effect and remain useful throughout their range. Review by listening as well as measurement. Factory presets should reopen identically from an ordinary preset file and a saved DAW project.

Browser acceptance: filtering and favorites survive restart; duplicate names remain distinct; save failures preserve the previous file and edited sound; imports cannot escape the destination directory; malformed files show actionable errors; playback stays responsive while indexing. Keyboard navigation, readable scaling, clear selection, and a manageable window size deserve actual GUI checks in the supported host.

### 7.4 Performance macros and musical expression

Begin with **Brightness, Body, and Width**, using real capabilities of the improved engine. Brightness can map cutoff and harmonic balance; Body can map oscillator balance and envelope/filter behavior; Width can map stereo unison spread and detune within sensible limits. Hand-curated mappings are a better starting point than automatically invented routes.

Expose a small fixed set of macro parameters with stable host IDs, such as `macro_brightness`, `macro_body`, and `macro_width`. A route specifies source, target parameter ID, depth, curve, bounds, and base-value semantics. Persist mappings with the sound. Validate supported destinations and conflicting routes on the control side, then pass bounded, preallocated routing data into DSP.

Evaluate macro modulation in the effective per-sample or per-block parameter frame while retaining the host's underlying base values. Do not repeatedly overwrite host parameters whenever a macro moves: that creates competing automation, noisy gestures, and ambiguous undo. Define how automated base values and macro values combine, including logarithmic controls such as cutoff. The UI can distinguish base and effective values when that helps editing. Keep parameter smoothing consistent and advance each smoother once per sample.

Add useful velocity and mod-wheel behavior using the same routing foundation. Pitch bend, sustain, mono/legato/glide, and voice transitions belong to the instrument-quality track; presets should demonstrate only expression that actually works. Delay MPE until target users request it and the event/voice ownership model can support it reliably.

**Movement** requires an actual modulation source, initially one tempo-aware or free-running LFO with a limited destination set. **Space** requires an effect such as delay or reverb. These are sound-changing product additions with CPU, tail, state, and matching implications. Add them after evidence that the core editing workflow earns use; do not label an unrelated detune control “Space.”

Macro acceptance includes automation record/playback, preset/DAW recall, base-parameter automation during macro changes, extreme routes, multiple simultaneous voices, and allocation-free processing. For generated mappings, render several positions before presenting them, checking loudness shifts and unstable extremes. A playable generated sound needs musical control ranges, not merely syntactically valid routes.

### 7.5 Learning from actual changes

Build an optional “Learn this sound” view from the verified before/after patch diff. Highlight two to four important changes and explain the expected audible consequence in plain language. Ground explanations in actual values, route changes, and measured features. Model-generated wording can improve readability, but it cannot be the authority on which controls changed or claim guaranteed causality for interacting parameters.

Provide one-click overall before/after audition and selected-change demonstrations through temporary candidate snapshots. Those demonstrations must not silently mutate the committed patch. Preserve identical phrase, velocity, timing, and comparison gain; explain when a change interacts with others. An attack demonstration should isolate an attack change, while a complex timbre change may need to remain grouped.

Acceptance: highlighted controls match the committed transaction, undo also restores the explanation's reference state, previews cannot overwrite ongoing work, and explanations remain available offline through deterministic templates. A full lesson system is a later product decision, supported by actual learner or educator demand.

## 8. Distribution and Commercial Validation

### 8.1 Start with one supported operating system

Release the first controlled-editing beta on one OS and a small tested DAW set. Choose it using the initial testers' actual setups; do not assume the development machine represents the market. Keep build support for other platforms, but avoid advertising compatibility before clean-machine and host checks pass. At ten hours per week, every additional supported OS creates recurring release and support work.

After the workflow earns repeat use, expand native build/test jobs to Windows and macOS, then retain Linux as a supported or community-tested tier according to evidence. The current [workflow](../../.github/workflows/rust.yml) is Ubuntu-only and publishes automatically on a version change. Replace this with verification jobs and one gated release job that runs after required artifacts and release-readiness checks succeed. Confine release credentials and write permissions to that final job.

### 8.2 Packaging and host verification

Bundle explicitly from release artifacts with a locked dependency graph. The existing [xtask entry point](../../xtask/src/main.rs) delegates to NIH-plug's bundler; its pinned implementation forwards additional build arguments, including `--release` and `--locked`. Use:

```sh
cargo run --locked --package xtask --release -- bundle osc3-mcp-rust --release --locked
```

Here the first pair applies to the helper and the second to the plugin build. Inspect the produced bundle and load that exact artifact; a separate earlier release build does not establish that bundling selected it. Pin the toolchain/dependencies, attach version/source metadata and checksums, and package the matching preset bank and dependency notices. Preserve the vendored baseview patch until a separately verified replacement exists.

For Windows, build natively with the supported target, package standard VST3/CLAP locations, check runtime dependencies on a clean machine, and provide uninstall behavior that preserves user presets. Evaluate Authenticode signing for the commercial release. For macOS, ship Apple Silicon first if that fits testers; support Intel or universal binaries only when both architectures have been validated. Plan Developer ID signing, notarization, and stapling for normal distribution. Consult [Apple's distribution documentation](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution) during implementation.

Suggested initial host candidates are Windows FL Studio plus Reaper, or macOS Reaper plus Ableton Live; choose based on recruitment rather than committing to all immediately. Add a CLAP-capable host such as Bitwig when testing CLAP. Track OS, CPU architecture, plugin format, host version, sample rate, and buffer size. The current project exports VST3/CLAP; **Logic support requires an AU path** and should not be advertised merely because a macOS build exists.

Use the existing [manual checks](../TESTING.md#manual-smoke-checks) and extend them to scan/install, editor reopen, multiple instances, automation, save/reopen after upgrade, offline bounce, tails, unavailable providers, sample-rate changes, and small buffers. Exercise high-DPI layout, clipboard/dialog focus, cancellation during transport, and standalone audio/MIDI configuration. Automated validators complement actual host testing and listening; they do not replace them.

### 8.3 Onboarding, credentials, and support

First launch should produce a playable factory sound immediately. A short example task can teach “select a patch, request a controlled variation, compare, keep or undo.” Introduce provider setup when the user invokes a feature that needs it. Keep conventional editing, saved sounds, preset browsing, and any local matcher usable offline.

Improve [settings](../../src/ui/settings.rs) with a connection test, masked credentials, explicit persistence errors, and provider-specific help. Test tool-call capability separately from audio-input capability: a model that can edit parameters may not accept reference audio. Model names/defaults change, so validate actual configured capabilities and offer actionable failure states. Preserve OpenRouter, Google AI Studio, and Ollama support, request-time external configuration reload, and current migration behavior.

Move keys/tokens toward OS credential storage with a migration from the existing config fields. Keep them outside DAW projects and exported presets, redact diagnostics, and leave recoverable settings when storage fails. Provide local operation-status details, a clear cancel action, and a support export containing only necessary versions/error codes unless the user explicitly includes more. Document supported hosts, known limitations, installation, reference requirements, cloud upload behavior, and refund/support terms before taking payment.

### 8.4 Product trials and release gates

Recruit 10–20 producers from the intended niche in small waves. Give each tester the same tasks: improve a supplied patch while preserving its attack; produce and compare three variations; save/reopen the choice in a DAW; use it in a short musical phrase. The later matching trial adds isolated reference bass, lead, and pluck tasks plus deliberately unsupported examples. Include a manual/current-workflow baseline.

Record time to a usable sound, completion without help, candidate kept, required extra edits, failure reasons, weekly return use, and actual willingness to pay. A retained sound in a track is stronger evidence than a flattering similarity score. Ask why users chose or rejected patches, and observe sessions rather than relying only on ratings. Collect telemetry only with clear consent; an anonymous structured feedback form is enough initially.

Proposed beta gates are **70% completing a usable target sound within ten minutes**, **40% returning during a second week**, and **at least five independent paid purchases** at the proposed offer. State counts alongside percentages: seven successes among ten testers is informative but does not establish market size. Adjust thresholds before each trial, then preserve them during evaluation. If editing earns use but matching disappoints, sell the proven workflow with accurate scope and continue matcher research separately.

Before paid distribution, require no known critical audio/recall/automation defects in the declared matrix, reliable cancel/restart, clean-machine installation, offline project recall, recoverable save failures, and support documentation. Similarity claims require blind held-out listening results; unsupported reference types need clear expectations.

### 8.5 Pricing, licensing, and optional cloud

Treat **$49 for the beta** and **$79–99 for a mature perpetual license** as hypotheses to test, not established market prices. Clarify included updates and charge separately for optional managed cloud only after observing real consumption. Measure conversion, refunds, repeated use, and support burden before changing price or expanding scope.

Resolve the exact pinned dependency license inventory before distribution. [NIH-plug](https://github.com/robbert-vdh/nih-plug#licensing) still identifies its VST3 bindings as GPLv3; [GNU permits commercial sales](https://www.gnu.org/licenses/gpl-faq.en.html#DoesTheGPLAllowMoney) subject to those terms. [Steinberg's current SDK is MIT](https://steinbergmedia.github.io/vst3_dev_portal/pages/FAQ/Licensing.html), but that does not automatically relicense the third-party bindings already linked. Choose compliant paid open-source distribution or investigate a verified permissive replacement; changing the package license alone is insufficient. Track framework maintenance risk without making a rewrite a prerequisite.

Managed cloud should follow demonstrated demand for easier setup and measured economics. Add an optional backend behind the shared runner: authenticated jobs, idempotency keys, bounded queue/workers, per-job caps, usage ledger, credit reservation/settlement, cancellation, retries, and documented refunds. Keep provider credentials on the server and user tokens in OS storage. Explain upload/retention, use only the selected cropped reference, and retain source audio only for a stated necessary period.

Return validated proposals to local transactions; the service never directly controls live host state. A cancelled, stale, timed-out, duplicate, or version-incompatible response cannot change the patch. Account expiration, exhausted credits, outages, and model retirement must never block offline playback or DAW recall. Measure cost per successfully retained patch, including retries, infrastructure, fees, and support. Price credits from that evidence; avoid an unlimited-AI promise before usage is understood.

## 9. Verification and Release Gates

### 9.1 Separate evidence by the kind of change

Use the existing [testing guidance](../TESTING.md) as the starting point. The current automated suite covers many audio/state/transport behaviors, but it is not a perceptual-matching benchmark or a substitute for loading the shipped artifact in a host.

| Change category | Required evidence | What passing it does not prove |
| --- | --- | --- |
| Mechanical refactor | Existing independent fixtures and before/after audio parity | A new algorithm sounds better |
| Lifecycle/validation fix | Regression reproducing the defect, plus existing coverage | Every provider/host handles all failure cases |
| Sound algorithm change | Spectral/energy/timing checks, listening and CPU comparison | Old patches remain sonically identical |
| Interaction change | Model tests plus observed GUI/host tasks | Users will return or pay |
| Matching change | Held-out baseline comparison, listening and resource measurements | Universal matching accuracy |
| Release change | Clean-machine install and actual packaged-artifact checks | An untested host/platform is supported |

Run relevant checks at implementation boundaries:

```sh
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked
```

Keep the debug test run that exercises the audio allocation guard. Release benchmarks complement it rather than replacing it. Do not repeatedly run the whole suite after document-only edits or unchanged passing checks; broaden verification when implementation changes, failures, or unresolved risks justify it.

### 9.2 Compatibility suite

Maintain independent fixtures for:

- Existing plugin identity and the original 43 parameter IDs.
- Historical presets, including missing-field defaults and malformed/future-version errors.
- Nondefault patches across all current controls.
- Current provider configuration formats and migrations.
- Existing DAW projects, automation and saved plugin state.
- Representative baseline audio renders with known note schedules.

When adding parameters, preserve an explicit fixture for the original IDs and add separate checks for new IDs; do not simply replace the old assertion with a larger generated catalog. Changes to displayed names, units, frequency interpretation, enum ordering, or defaults can also affect usability and saved behavior and deserve review.

For the current oscillator frequency control, preserve its existing relationship to MIDI tuning during refactoring. Its rendering interpretation is a ratio relative to 440 Hz. Improve AI descriptions/UI wording deliberately; do not silently change the mathematical meaning under the same automation ID.

### 9.3 Concurrency and commit scenarios

Use scripted delayed mock responses and deterministic barriers. Tests should terminate through bounded timeouts rather than depend on an arbitrary sleep winning a race.

| Scenario | Expected result |
| --- | --- |
| Stop A, start B, complete A late | No mutation, history entry, transcript result or busy-state change from A |
| Upload a new reference during analysis | Old source generations are rejected |
| Switch tabs during work | Feature state and valid operation ownership survive |
| Close editor during work | No further live commands; services/resources shut down correctly |
| Malformed candidate or tool arguments | No partial parameter write or accidental preset save |
| Model attempts to modify locked controls | Rejected or constrained under the documented rule |
| Host/manual edit changes proposal baseline | Relevant conflict detected; newer work preserved |
| Accept while transport/automation is active | Documented host behavior; accurate pending/applied outcome |
| Undo after a later touched-field edit | Newer edit preserved or explicit full restore chosen |
| Save immediately after acceptance | Saved immutable intended result, not an intermediate capture |

A snapshot read from several atomic parameters is not inherently a simultaneous host transaction. Define stable-snapshot/readback strategy where the framework allows it, detect observed divergence, and characterize remaining active-automation behavior. Avoid promising total concurrency guarantees that the host API cannot supply.

### 9.4 Real-time and multi-instance suite

- [x] Fresh-thread first preview, not only a prewarmed thread. (Debug regression evidence; host smoke remains open.)
- [x] Replacement at EOF, repeated restart and different sample rates. (Debug regression evidence; host smoke remains open.)
- [x] Full command/retirement queues, with documented bounded fallback. (Debug regression evidence; host smoke remains open.)
- [x] No callback allocation or deallocation, including final buffer reclamation. (Debug regression evidence; host smoke remains open.)
- [ ] Maximum host voices/unison plus keyboard audition and automation.
- [ ] Several plugin instances while matching runs in the background.
- [ ] Measured callback deadline margin at selected buffer sizes/sample rates.
- [ ] Engine sample-rate changes, reset, choke, sustain release and pitch bend.
- [ ] Preview never leaks into an offline bounce under the specified policy.
- [ ] Matching memory and queues remain bounded over repeated operations.

Record machine, operating system, build profile, sample rate, buffer size, patch and instance count with every performance report. Do not select a minimum machine from an unmeasured expectation.

### 9.5 Matching and content release gate

For a matching build, record corpus version, engine/matcher revision, allowed search budget, reference preparation, objective weights, baseline results and listening protocol. Keep the final test collection separate from development tuning. Report per-family results and difficult cases, not only the overall mean.

Distinguish these outcomes:

- Resemblance to the reference note.
- Usefulness as a starting sound in a track.
- Playability across register, velocity and expression.
- Time saved relative to the user's existing workflow.

Each retained factory preset should have a content checklist and source-rights record. Each advertised matching class should have held-out examples demonstrating its limitations. Do not introduce a confidence percentage until the displayed number has a meaningful calibrated interpretation.

### 9.6 Release sign-off record

Before each distributed build, retain:

- Source commit/version, locked dependencies and engine/schema revisions.
- Completed automated checks and relevant manual host matrix.
- Confirmation that the exact packaged release artifact was tested.
- Installer/signing/notarization results where applicable.
- Included library version, notices and source/license obligations.
- Known issues, migration notes and accurate supported capabilities.
- Recovery instructions for failed configuration/preset storage.
- Support/refund process and provider availability assumptions.

For a paid beta, require no known critical sound-loss, project-recall, stale-mutation or automation defects in the advertised scope. Lower-priority issues can be documented, but the buyer must be able to complete the promised workflow.

## 10. Implementation Backlog and Suggested Change Boundaries

### 10.1 Use small, reviewable work packages

The following tickets are proposed backlog items, not requests to publish issues or begin implementation automatically. Keep structural cleanup, defect correction and product behavior changes independently reviewable. Reconcile shared work with the R0–R10 tasks in [REFACTOR_PLAN.md](REFACTOR_PLAN.md).

| ID | Work package | Dependency | Acceptance evidence |
| --- | --- | --- | --- |
| P01 | Define supported user tasks, first host/OS and discovery questions | None | Five observed workflows and written scope |
| P02 | Inventory pinned licenses and choose distribution path | None | Dependency/asset notices and documented decision |
| P03 | Capture compatibility/audio fixtures and preserve current edits | None | Historical presets/IDs/audio baseline retained |
| P04 | Correct build hygiene and explicit release bundling | P03 | Intended profile and locked artifacts verified |
| P05 | Implement coherent preview commands and non-audio reclamation | P03 | Fresh-thread/replacement/full-queue callback checks |
| P06 | Move feature models/services to stable editor ownership | P03 | Tab switch and editor-close scenarios |
| P07 | Add job/source identity, fresh cancellation and stale rejection | P06 | Stop/restart and reverse-completion regressions |
| P08 | Bound network/body waits and CPU-worker concurrency | P07 | Timeout/cancel/multi-instance evidence |
| P09 | Strict argument/numeric/enum validation | P03 | Invalid input causes no side effects |
| P10 | Define queued/applied/failed command outcomes | P07, P09 | Confirmed write/read/save behavior in tests and host |
| P11 | Canonical parameter access and compatibility adapters — implemented | P09, P10 | Original 43-parameter contract, presets/audio and 144-test suite pass; external host checks remain open |
| P12 | Share AI transport mechanics and configured client | P07, P10 | Both feature suites retain payload/round behavior |
| P13 | Reliable atomic persistence and visible save/reload errors | P06 | Previous file survives failure; external edits supported |
| P14 | Introduce typed PatchState and complete proposal validation | P11 | Snapshot conversion and malformed-candidate coverage |
| P15 | Execute AI tools against a draft; return proposal/save intent | P12, P14 | Generation never mutates live instrument |
| P16 | Add acceptance coordinator and baseline conflict handling | P10, P15 | Accurate applied result and newer edits preserved |
| P17 | Add changed-control display and Apply/Discard | P16 | Observed user task completed without confusion |
| P18 | Add bounded local undo/redo and conflict-aware restore | P16 | Accepted edits recoverable; host limits documented |
| P19 | Add parameter/group locks | P14, P16 | Adversarial model output cannot bypass locks |
| P20 | Extract plain DSP engine preserving current audio | P03 | MIDI/smoothing/output parity |
| P21 | Add deterministic offline renderer and versioned cache keys | P14, P20 | Plugin/offline settled-patch parity |
| P22 | Add cached candidate auditions and comparison controls | P05, P21 | No live writes; predictable routing/switching |
| P23 | Introduce bandlimited oscillator implementation and sound policy | P20, P21 | Listening/spectral/CPU/legacy-session evidence |
| P24 | Add true stereo unison | P20, P23 | Stereo/mono/normalization and performance checks |
| P25 | Implement pitch bend, sustain and note/channel ownership | P20 | Sample-timed expression, release and recall checks |
| P26 | Improve click behavior and profile the supported engine load | P23–P25 | Transition listening and measured callback margin |
| P27 | Implement PresetRepository and metadata migrations | P13, P14 | Old files load; user files survive errors |
| P28 | Add browser, favorites, dirty state and import/export | P18, P22, P27 | Offline GUI and persistence task checks |
| P29 | Curate factory presets and deterministic audition phrases | P21, P26–P28 | Content checklist completed for each retained sound |
| P30 | Add basic persisted macro and velocity/mod-wheel routes | P14, P20, P27 | Neutral legacy behavior and automation/recall |
| P31 | Improve provider onboarding and credential migration | P12, P13 | Tool/audio capability checks and recovery paths |
| P32 | Package first supported native beta and write support material | P04, P26–P31 | Clean-machine install and declared host matrix |
| P33A | Run early controlled-editing alpha sessions | P17–P19 | Observed comprehension, task success and next usability corrections |
| P33B | Run packaged editing beta and pricing experiment | P32, P33A | Completion, repeat use and actual-payment counts |
| P34 | Build stereo ReferenceSelection and crop/pitch/gate correction | P07, P14 | Preparation fixtures and observed correction workflow |
| P35 | Add feature extraction and candidate retrieval baseline | P21, P29, P34 | Held-out retrieval/heuristic comparisons |
| P36 | Build synchronized reference/candidate A/B | P05, P22, P34 | Coherent generation/rate and loudness-switching checks |
| P37 | Implement bounded discrete/continuous refinement search | P21, P35 | Best-so-far result, deterministic budgets and cancel |
| P38 | Tune regional objective and retain diverse candidates | P36, P37 | Held-out listening improvement vs equal-budget baseline |
| P39 | Add failure detection and calibrated quality categories | P34, P38 | Unsupported/reference-uncertainty cases handled |
| P40 | Verify sustained multi-instance matching resource bounds | P36–P39 | CPU/memory/callback evidence under DAW load |
| P41 | Run reference-matching producer trial | P33B, P39, P40 | Time saved, retained patches and repeated use |
| P42 | Add explanations from real diffs and isolated learning previews | P18, P22, P30 | Accurate highlighting and nonmutating auditions |
| P43 | Add movement/space templates only when demand warrants | P30, P41 | Real modulation/effects, state/tails/CPU verified |
| P44 | Expand native platform/host support selectively | P32, P41 | Each new advertised environment passes release matrix |
| P45 | Investigate managed cloud if setup friction hurts paid adoption | P31, P33B/P41 | Demand and retained-patch cost evidence |

### 10.2 First implementation batch

Start with a small set that reduces risk immediately:

1. Preserve baseline fixtures and identify existing edits (P03).
2. Fix preview lifetime/coherent handoff and service ownership (P05/P06).
3. Add identified jobs and cancellation regressions (P07/P08).
4. Validate external input and define applied-write outcomes (P09/P10).
5. Consolidate canonical parameter access and shared AI transport as the required prerequisites (P11/P12).
6. Add typed drafts and proposal execution (P14/P15).
7. Add Apply/Discard, local undo and locks (P16–P19).
8. Run early observed alpha sessions (P33A) before completing the packaged-beta prerequisites.

This batch reaches a controlled-editing alpha before advanced matching. The packaged paid-beta trial (P33B) additionally requires the instrument, library, onboarding and distribution work leading to P32. Start the shared-engine parity spike once the patch contract is stable. Keep any initial reference-search experiment behind developer-only controls until it uses safe ownership and produces evaluated output.

### 10.3 Definition of done for an engineering ticket

- [ ] The problem, intended behavior and compatibility effect are written down.
- [ ] The implementation has a single clear owner/boundary.
- [ ] Relevant defect or behavior tests are meaningful and pass.
- [ ] Necessary manual host/GUI/listening checks are recorded.
- [ ] Any numerical changes have measured or audible justification.
- [ ] No new unbounded worker, queue, route count or callback ownership gap exists.
- [ ] Errors and cancellation leave usable recoverable state.
- [ ] Documentation reflects the shipped behavior; temporary paths are removed or tracked.
- [ ] The next ticket's dependency is now actually usable.

## 11. Risks, Decisions, and Scope Controls

### 11.1 Risk register

| Risk | Early signal | Control or response |
| --- | --- | --- |
| Engine cannot represent valuable references | Search finds low-value results despite large budgets | Examine failure families; add one justified sound capability or narrow scope |
| Objective disagrees with listeners | Better numerical scores produce worse selections | Regional weighting, blind comparisons and held-out tuning |
| Proposal apply races host automation | Pending/mixed states or overwritten edits | Validated diffs, observable outcomes and explicit host behavior |
| Old sessions change sound | Legacy fixtures differ after DSP upgrade | Separate extraction/upgrades; engine revision with verified compatibility policy |
| Preview reclamation disrupts callback | Fresh-thread or replacement allocator activity | Preallocated handoff, retirement ownership and bounded saturation policy |
| Many instances overload the DAW | Matching slows real-time audio | Shared process resource cap, lower-priority workers and measured budgets |
| Provider setup blocks adoption | Users cannot finish connection setup | Capability checks/help first; managed service only after paid demand |
| Packaging consumes the schedule | Repeated clean-machine/host failures | One initial supported platform, reproducible native builds and small matrix |
| Licensing changes distribution assumptions | Dependency inventory contradicts intended model | Resolve early; separately estimate any wrapper replacement |
| Feature breadth outruns solo capacity | Several half-finished engines/interfaces | One feature in progress; defer work without a gate-backed reason |
| Good demo but little repeated use | Trial users praise it but do not return | Observe real track tasks; measure retained patches and payment |
| Support costs exceed price | Repeated assistance/refunds | Better onboarding, clearer scope, realistic price and support accounting |

### 11.2 Decision records to write before implementation

Use short architecture/product decision records. Each should state the question, chosen behavior, alternatives, compatibility consequences, evidence and reconsideration trigger.

- **D01:** Initial customer, sound families and supported host/platform.
- **D02:** Distribution licenses and dependency-maintenance approach.
- **D03:** Proposal tool semantics and save/load behavior.
- **D04:** Host application confirmation and active-automation conflict policy.
- **D05:** Local undo versus full restoration and DAW undo expectations.
- **D06:** Preview command/reclamation ownership and offline-export routing.
- **D07:** Shared frame/smoothing semantics and renderer reset policy.
- **D08:** Sound revision and old-project audio compatibility.
- **D09:** Preset envelope, host-state data and library-index separation.
- **D10:** Macro base/effective values, curves, route limits and automation.
- **D11:** Reference preparation, unknown note-off and unsupported input behavior.
- **D12:** Objective, cache fingerprint, search/resource budgets and evaluation splits.
- **D13:** Beta offer, payment/update terms and validation gates.
- **D14:** Optional managed service retention, cost/cancellation and offline guarantees.

### 11.3 Scope that requires a new estimate

Keep the following outside the ordinary milestone total unless a later decision explicitly adds them:

- Replacing the plugin framework or building a new VST3 wrapper.
- Audio Unit/Logic support or additional plugin formats.
- Full-track semantic instrument separation.
- General acoustic-instrument, drum or multi-note reconstruction.
- Large wavetable/FM/granular engines or broad effects racks.
- Neural parameter prediction or differentiable surrogate training.
- Cloud accounts, billing infrastructure and a managed inference service.
- Multiplayer collaboration, community marketplace or social features.
- Advanced MPE and arbitrary modulation matrices.

Basic noise, one LFO or one effect can be small compared with these programs, but still has audio, state, automation, CPU and evaluation costs. Add each as a deliberate ticket with a supported customer task.

## 12. Weekly Execution and Replanning

### 12.1 A sustainable ten-hour week

| Activity | Initial weekly allocation | Output |
| --- | ---: | --- |
| Implementation | 6 h | One small usable increment |
| Verification and integration | 2 h | Relevant tests, host/audio checks and cleanup |
| Users, content and release work | 2 h | Feedback, preset review, documentation or packaging |

Move time between these categories when a milestone requires it, but keep noncoding work visible. Prefer two or three focused implementation sessions over many simultaneous experiments. Maintain one substantial engineering item in progress and a small queue of ready next tickets.

### 12.2 Review cadence

- At the end of each work session, record the next concrete action and any unresolved issue.
- Weekly, update completed tickets, effort remaining and the most important uncertainty.
- Every two to four weeks, demonstrate a user-visible increment and obtain feedback.
- At each milestone gate, revise scope and estimates from evidence.
- Before broadening matching, identify which failure class would improve and how success will be measured.
- Before expanding a platform, account for its ongoing release and support cost.

Do not spend a month consolidating every module before showing something useful. Complete critical lifecycle/ownership fixes, then deliver a controlled-editing vertical slice. Likewise, do not treat a matching research spike as finished because it produces a plausible patch once; require baseline and held-out comparisons.

### 12.3 Replanning triggers

Re-estimate when any of these occurs:

- A licensing/framework constraint changes the distribution path.
- Shared-engine parity exposes a substantial smoothing/state mismatch.
- The required matching quality is not improving under reasonable budgets.
- Target producers want a different workflow than the planned beta.
- A new host/platform needs significant support work.
- Background processing interferes with live audio on supported hardware.
- Payment evidence supports a narrower product than the original scope.

When time is limited, reduce supported breadth before weakening correctness or recall. A focused instrument with predictable editing and accurate claims is a viable milestone; a large feature list with unreliable state is not a release gate.

## 13. Sources and Evidence

### 13.1 Repository evidence

This roadmap is based on the working tree reviewed on October 7, 2026, including existing provider/UI changes. Source links point to current files and can move as implementation proceeds.

- [REFACTOR_PLAN.md](REFACTOR_PLAN.md): detailed compatibility-preserving refactoring, lifecycle and preview-ownership work.
- [TESTING.md](../TESTING.md): regression coverage and current release smoke checks.
- [src/lib.rs](../../src/lib.rs): live processing, current output stage, MIDI and plugin identity.
- [src/params.rs](../../src/params.rs): host parameters and defaults.
- [src/ai/bridge.rs](../../src/ai/bridge.rs), [src/ai/tools.rs](../../src/ai/tools.rs): current parameter/tool side effects.
- [src/ai/llm.rs](../../src/ai/llm.rs), [src/ai/chat_ui.rs](../../src/ai/chat_ui.rs): providers, request loop and chat state.
- [src/ai/preset.rs](../../src/ai/preset.rs): current preset schema and persistence.
- [src/audio_copy/analyze.rs](../../src/audio_copy/analyze.rs), [src/audio_copy/separate.rs](../../src/audio_copy/separate.rs): current analysis and heuristic separation.
- [src/audio_copy/decode.rs](../../src/audio_copy/decode.rs), [src/audio_copy/playback.rs](../../src/audio_copy/playback.rs): current mono import and audition behavior.
- [.github/workflows/rust.yml](../../.github/workflows/rust.yml), [xtask/src/main.rs](../../xtask/src/main.rs): current distribution starting point.
- [vendor/README.md](../../vendor/README.md): local baseview patch and maintenance rationale.

### 13.2 External references

The external product/license information was checked during the project review. Recheck prices, platform support, provider capabilities and distribution requirements when implementing or publishing; they can change.

| Reference | Why it matters |
| --- | --- |
| [Synplant 2](https://soniccharge.com/synplant) | Local reference-audio-to-editable-patch functionality already exists; differentiation needs quality and workflow evidence |
| [Vital](https://vital.audio/) | A capable full-feature synth is available free; ordinary synthesis breadth alone is a weak entry position |
| [MicroMusic](https://micromusic.tech/) | Audio-to-presets for established synths is an existing competitive workflow |
| [NIH-plug licensing](https://github.com/robbert-vdh/nih-plug#licensing) | Framework and VST3-binding licenses need separate treatment |
| [Pinned VST3 binding manifest](https://github.com/robbert-vdh/vst3-sys/blob/b3ff4d775940f5b476b9d1cca02a90e07e1922a2/Cargo.toml) | Exact locked binding declares GPLv3 |
| [GNU GPL commercial-sales FAQ](https://www.gnu.org/licenses/gpl-faq.en.html#DoesTheGPLAllowMoney) | Commercial sale is compatible with GPL obligations |
| [Steinberg SDK licensing](https://steinbergmedia.github.io/vst3_dev_portal/pages/FAQ/Licensing.html) | Current upstream MIT license does not by itself relicense third-party bindings |
| [YIN pitch-estimation research](https://pubmed.ncbi.nlm.nih.gov/12002874/) | Candidate starting method for periodic isolated-note pitch estimation |
| [DDSP research](https://arxiv.org/abs/2001.04643) | Motivation for interpretable synthesis and multiscale spectral comparison |
| [Multi-Scale Spectral Loss Revisited](https://www.audiolabs-erlangen.de/content/05_fau/professor/00_mueller/03_publications/2023_SchwaerM_MultiScaleSpecLoss_IEEE-SPL.pdf) | Spectral objectives have limitations and need listening validation |
| [Apple distribution documentation](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution) | Reference for macOS signing/notarization implementation |

Prices, effort estimates, performance targets, cohort thresholds and proposed confidence categories in this document are planning hypotheses. Repository behavior, historical test results and researched external facts are identified separately. Update the roadmap when implementation measurements or customer evidence change those assumptions.
