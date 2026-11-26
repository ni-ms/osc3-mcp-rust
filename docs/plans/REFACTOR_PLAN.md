# Refactoring and Improvement Plan

**Project:** `osc3-mcp-rust`  
**Reviewed:** October 7, 2026  
**Objective:** Simplify implementation and ownership while preserving synthesis, host compatibility, AI assistance, Audio Copy, and existing saved data.

## Status after the Nice-plug migration

The numbered phases and checkboxes below record the October review. The current
tree already uses Nice-plug, typed control-side parameter access, cancellable job
tickets, and bounded playback queues with callback-safe buffer retirement.
Independent compatibility fixtures and allocation guards are in place. See
[verification history](../TESTING.md) for the earlier 144-test baseline. The migrated workspace passes 188 tests. The remaining
cleanup here concerns editor construction, shared AI rounds and Audio Copy model
ownership. Reassess other historical items against current code before scheduling.

## 1. Recommendation

Keep the current package and its main feature boundaries. Concentrate the refactor on repeated parameter mappings, asynchronous job ownership, duplicated AI transport, and repeated UI construction.

The project already has useful foundations:

- `SineParams` provides shared, atomic parameter values.
- The voice pool is allocated before audio processing.
- Parameter smoothers advance once per output sample and their values are shared across voices.
- GUI and AI edits use host automation gestures.
- DSP, audio decoding, separation, analysis, playback, and UI have identifiable module boundaries.
- Automated tests exercise synthesis, host integration, presets, transport, Audio Copy, and UI state.

Fix the identified lifecycle and real-time correctness gaps before consolidating those paths. Keep behavior fixes and mechanical refactors in separate commits where practical, so each change has a clear purpose and can be assessed independently.

## 2. Review Baseline and Limits

The review included the current working tree, including the existing uncommitted Google AI Studio changes. Those changes must remain part of the implementation baseline.

| Check | Observed result |
| --- | --- |
| `cargo test --workspace --locked` | Passed: 70 library tests, 3 standalone tests, and 13 integration tests; 86 total |
| `cargo clippy --workspace --all-targets --locked` | Completed with warnings |
| `cargo fmt --all -- --check` | Failed because several files need formatting |
| Preview handoff experiment | An isolated executable using the installed ArcSwap dependency observed one allocation on first reader use and two deallocations after replacement of a guarded buffer |
| Working tree | Existing edits in README, configuration example, AI, Audio Copy, and settings were reviewed and preserved |

The HTTP tests passed after localhost access was permitted for their mock servers. They used no live providers or paid API calls.

The ArcSwap experiment demonstrates possible allocator activity in the mechanism used by preview playback. First-use allocation depends on global bookkeeping-node reuse; it is not guaranteed on every fresh thread. This was an isolated dependency reproduction, not a measured DAW failure.

The review did not run live-provider requests, DAW/plugin loading, native GUI interactions, audio-device checks, or performance benchmarks. Passing automated tests therefore establishes a starting point, not coverage of every identified gap.

Source links below refer to the reviewed working tree. Line positions may move as implementation progresses.

## 3. Compatibility Requirements

Treat the following as explicit acceptance requirements throughout the work.

### Host and sound behavior

- Preserve all 43 parameter IDs and their grouping, ranges, defaults, smoothing, and value conversion.
- Preserve `CLAP_ID`, `VST3_CLASS_ID`, plugin formats, stereo output layout, and MIDI configuration.
- Preserve current oscillator waveforms, oscillator summation order, envelopes, filter behavior, velocity response, polyphony, and voice-stealing policy during structural refactors.
- Advance every smoother exactly once per sample.
- Preserve sample-offset MIDI handling and independence from block size.
- Preserve keyboard audition and its independence from host MIDI on the same pitch.
- Keep allocations, deallocations, blocking waits, file access, and network access outside the audio callback.
- Preserve balanced host Begin/Set/End gestures. Continuous knob drags must remain continuous gestures.

### Saved data and AI behavior

- Preserve flat preset JSON keys, schema-version handling, and legacy filter-envelope defaults.
- Preserve the configuration path, serialized field names, provider-specific credentials, temperature, and first-launch behavior.
- Preserve externally edited configuration being reloaded when requests start.
- Retain OpenRouter, Google AI Studio, and Ollama support, including the current uncommitted additions.
- Preserve canonical tool names, valid parameter aliases, numeric strings, and accepted numeric integer-rounding behavior.
- Preserve chat's eight-round limit and Audio Copy's six-round limit. These limit request/tool-exchange rounds, not the total number of individual tool calls.
- Preserve separate chat/audio prompts, audio encoding, and normal completion behavior.
- Preserve complete echoed assistant tool-call messages, including opaque provider metadata.
- Preserve legacy configuration migrations, including repair of old OpenRouter model values.
- Preserve automatic settings saving and keep credentials outside host/project state.

### Audio Copy and UI behavior

- Retain currently enabled decoding formats, mono downmixing, and the 30-second limit.
- Retain separation choices, stem labels and classification, ML fallback messaging, local matching, cloud matching, audition, stop, and replay.
- Preserve local matching's inheritance of untouched parameters from the patch present when Match is pressed.
- Preserve existing UI controls, labels, layout, dark theme, and accents during extraction of shared builders.

Correcting stale jobs, lost tab state, invalid input handling, persistence failures, and preview ownership intentionally improves observable behavior. Document those corrections separately from changes expected to preserve output exactly.

## 4. Priorities and Dependencies

| Work item | Priority | Main benefit | Dependencies |
| --- | --- | --- | --- |
| R0 — Baseline and build hygiene | High | Reliable comparison and correct release packaging | None |
| R1 — Preview ownership | High | Safe callback handoff and reliable replay | Baseline |
| R2 — Job and feature lifecycle | High | Prevent stale work; preserve tab state | Baseline |
| R3 — Tool execution and input boundaries | High | Ordered edits and accurate tool results | Job identity for mutation rejection |
| R4 — Parameter mapping consolidation | Medium | Reduce repeated definitions and drift | Stable command/validation boundary |
| R5 — Shared AI runner | Medium | One transport/tool loop | Job lifecycle and tool semantics |
| R6 — Configuration and persistence | Medium | Less duplicated state; reliable saves | Stable editor ownership |
| R7 — UI and Audio Copy control flow | Medium | Smaller builders and responsive local matching | Job lifecycle; parameter access |
| R8 — DSP representation | Medium | Simpler fixed-size state | Audio comparison baseline |
| R9 — Measured performance work | Later | Reduce CPU/memory where justified | Structural refactors and benchmarks |
| R10 — Documentation and completion | Medium | Accurate maintenance instructions | Final implementation |

R1 and R2 can proceed independently. Build/configuration cleanup can also proceed alongside them. Parameter access and the shared runner can proceed in parallel once they share an agreed command/result contract. Keep DSP optimization separate from UI/transport changes.

## 5. Detailed Work Items

### R0 — Establish the comparison baseline and fix build hygiene

**Evidence:** [manifest settings](../../Cargo.toml#L48), [CI release/bundle steps](../../.github/workflows/rust.yml#L36), [testing guidance](../TESTING.md).

Tasks:

- [ ] Record the implementation baseline, including existing working-tree changes. Do not discard or silently exclude them.
- [ ] Retain independent tests of plugin identity and all 43 host parameter IDs.
- [ ] Add representative nondefault preset fixtures and deterministic audio comparisons for the paths that will change.
- [ ] Format the project in a separate mechanical commit.
- [ ] Move Windows linker configuration to `.cargo/config.toml`; remove ignored/redundant manifest settings. The binary already uses a Windows subsystem attribute.
- [ ] Make release bundling explicitly select release artifacts. The current workflow builds release artifacts but invokes the bundler without `--release`, which defaults to debug artifacts.
- [ ] Add formatting verification to CI and retain locked workspace tests and Clippy checks.
- [ ] Separate verification and publishing responsibilities where useful, with write permissions confined to publishing.

Acceptance:

- Existing regression tests pass.
- Manifest warnings from the ignored configuration keys are resolved.
- The release bundle uses the intended release profile.
- Audio/preset fixtures can serve as independent before/after comparisons.

### R1 — Make preview playback ownership explicit

**Evidence:** [preview shared fields](../../src/audio_copy/playback.rs#L21), [buffer publication](../../src/audio_copy/playback.rs#L50), [callback load](../../src/audio_copy/playback.rs#L71), [current allocation test](../../src/tests.rs#L44).

Problems:

- Samples, sample rate, cursor, and playing state are published independently.
- A callback processing an old buffer can overwrite the cursor or stop a newer audition.
- ArcSwap bookkeeping can allocate on first use; dropping a replaced guard can free its final owned buffer on the callback thread.
- The existing allocation test prewarms the same thread and never replaces an active buffer.

Tasks:

- [ ] Separate UI-facing preview commands from audio-owned playback state.
- [ ] Publish samples, sample rate, playback generation, and start/stop intent through a preallocated handoff.
- [ ] Let the callback own its cursor and consume commands at a defined boundary.
- [ ] Return retired buffer ownership to a non-audio thread for destruction.
- [ ] Define behavior when a command or retirement queue is full; never drop the final buffer owner on the callback as a fallback.
- [ ] Preserve current preview gain and nearest-sample resampling during this ownership change.

Validation:

- First playback on a fresh callback thread.
- Active-buffer replacement and restart immediately before EOF.
- Rapid Play/Stop/Play sequences and replacement at a different sample rate.
- No callback allocations or deallocations, including reclamation and full-queue cases.
- Existing mixing, stop, cursor, resampling, and stereo tests.

Acceptance: old callbacks cannot corrupt a newer audition, and every buffer's destruction has a documented non-audio owner.

### R2 — Introduce identified jobs and stable feature models

**Evidence:** [chat cancellation and completion](../../src/ai/chat_ui.rs#L172), [Audio Copy workers](../../src/audio_copy/ui.rs#L212), [reused cancel flag](../../src/audio_copy/ui.rs#L295), [tab content rebuilding](../../src/ui/tab_switcher.rs#L130), [panel model creation](../../src/ai/chat_ui.rs#L263).

Problems:

- Stop/Clear and subsequent requests share and reset one cancellation flag.
- Worker events have no request or clip identity.
- Older separation results can overwrite a newer upload, and older completion can clear a newer job's busy state.
- Feature models and runtimes are constructed in disposable tab content.
- Separation cancellation currently clears UI state without stopping CPU work.

Tasks:

- [ ] Introduce a small job ID type and explicit operation states such as idle, loading, separating, local matching, and AI matching.
- [ ] Create a fresh cancellation token for each operation.
- [ ] Track clip generation for work derived from an uploaded clip.
- [ ] Tag completion, progress, error, and parameter commands with their originating operation.
- [ ] Reject obsolete commands before any parameter mutation or result application.
- [ ] Define Stop as preventing further dispatch and rejecting stale events. Already queued host gestures cannot be retracted; cancellation must not promise rollback.
- [ ] Cancel pending HTTP/body reads and use explicit timeouts.
- [ ] Check cancellation between CPU-processing stages; bound concurrent heavy jobs.
- [ ] Invalidate older work on a new upload and define duplicate-start handling.
- [ ] Initialize chat and Audio Copy models at a stable editor scope, with one shared runtime/client.
- [ ] Let tab views bind to existing models. Preserve state when hidden; continue valid work under stable ownership and cancel it when the editor closes.

Validation:

- Delayed responses with Stop → Send and Clear → Send.
- Upload while separation is pending; completion in reverse order.
- Stale parameter commands, errors, and plain-text replies are rejected.
- Tab switches preserve transcript/input, clip, stems, and operation state.
- Editor closure cancels work and prevents further commands.

Acceptance: every asynchronous operation has an owner, identity, cancellation mechanism, and defined shutdown behavior.

### R3 — Define tool completion and validate external input

**Evidence:** [tool dispatch](../../src/ai/tools.rs#L89), [synchronous tool batch](../../src/ai/llm.rs#L379), [numeric conversion](../../src/ai/bridge.rs#L25), [argument fallback](../../src/ai/llm.rs#L283).

Problems:

- Parameter writes report success after events are queued, while subsequent reads/saves read live atomics immediately.
- The host can defer application beyond UI event delivery.
- Event delivery failures are discarded.
- Nonfinite numbers and unchecked conversions can enter normalization.
- Unknown enum strings silently select defaults.
- Malformed argument JSON becomes an empty object, which can cause unintended default-name preset saves.
- A structurally invalid successful response can be treated as an empty successful reply.

Tasks:

- [ ] Introduce structured tool commands/outcomes, including queued, applied, cancelled, and failed states where relevant.
- [ ] Preserve the framework's host-gesture route for parameter changes.
- [ ] Confirm host-observable application through supported notification/readback before dependent reads or saves; bound waiting and report unresolved application clearly.
- [ ] Do not equate UI delivery acknowledgement with host application.
- [ ] Propagate delivery/execution failures and apply operation-identity checks at the command boundary.
- [ ] Parse tool arguments into explicit results and validate required fields.
- [ ] Reject nonfinite numeric values and overflow; use checked integer conversion and document accepted rounding semantics.
- [ ] Preserve valid aliases, but reject unknown enum values in tool calls. Keep any required legacy-preset fallback behavior isolated in the preset adapter.
- [ ] Validate the minimal response envelope and retain provider extensions without building an exhaustive API model.

Validation:

- One response containing set → get → save returns/saves confirmed new values.
- Malformed input emits no partial gesture and performs no disk write.
- Nonfinite values, integer overflow, missing fields, invalid enum names, and missing response choices.
- Delivery failure and application timeout.
- CLAP and VST3 host smoke checks, including deferred host edits and inactive processing.

Acceptance: successful tool results accurately describe what happened, and invalid external input cannot produce partial mutations.

### R4 — Consolidate parameter access and mappings

**Evidence:** [preset declaration/capture/apply](../../src/ai/preset.rs#L34), [parameter-name dispatch](../../src/ai/bridge.rs#L100), [tool metadata](../../src/ai/tools.rs#L26), [gesture helper](../../src/ai/bridge.rs#L14).

Tasks:

- [x] Move the one-shot Begin/Set/End helper into a neutral parameter-access module.
- [x] Add concrete oscillator and ADSR helpers to remove repeated group operations.
- [x] Consolidate canonical names, types, aliases, read/write mapping, and descriptions in a small typed catalog where duplication remains.
- [x] Derive tool range descriptions from parameter definitions where practical, avoiding separately maintained numeric ranges.
- [x] Reuse mapping logic in presets, AI, and one-shot GUI controls.
- [x] Keep the flat preset DTO and all serialized names/defaults compatible.
- [x] Keep named nested host parameter groups intact and keep runtime string lookup outside DSP.
- [x] Remove superseded mapping/conversion paths after migration.

Validation:

- All 43 parameters map to distinct expected host pointers.
- Independent compatibility fixtures verify host IDs and tool/preset names.
- Capture/apply and individual writes agree for nondefault values across every parameter.
- Existing clamping, alias, numeric-string, and legacy-schema tests pass.

Acceptance: adding a parameter requires fewer independently maintained mappings, with compatibility tested against an independent contract.

Implemented as P11; see [roadmap evidence](PRODUCT_IMPLEMENTATION_ROADMAP.md#26-p11--canonical-parameter-access-and-compatibility-adapters) and [testing contracts](../TESTING.md#p11-canonical-access-verification). The 144-test suite passes; real-host/GUI verification remains open.

### R5 — Extract the common AI transport/tool loop

**Evidence:** [chat runner](../../src/ai/llm.rs#L311), [cloud runner](../../src/audio_copy/cloud.rs#L86), [duplicated argument parser](../../src/audio_copy/cloud.rs#L43), [chat-specific tool logs](../../src/ai/tools.rs#L109).

Tasks:

- [ ] Extract one runner accepting prepared messages, provider configuration, round limit, cancellation, and a tool executor.
- [ ] Reuse request sending, response parsing, HTTP errors, tool rounds, and cancellation handling.
- [ ] Return structured completion and progress outcomes; adapt them to feature-specific Vizia events at the UI boundary.
- [ ] Validate a minimal response view while preserving complete assistant tool-call messages and unknown provider metadata for the next request.
- [ ] Keep chat history/prompt creation in the chat feature and audio encoding/prompt creation in Audio Copy.
- [ ] Remove chat-specific logging from shared tool execution.
- [ ] Share one configured HTTP client with explicit timeouts.
- [ ] Preserve eight chat rounds, six Audio Copy rounds, and distinct normal completion wording.
- [ ] Move provider configuration out of the runner module while retaining the existing shared protocol and simple provider selection.

Validation: existing chat and cloud mock fixtures, multi-round tool execution, provider auth/body construction, round limits, cancelled requests, malformed responses, and feature-specific progress/completion routing.

Acceptance: one implementation owns the transport/tool-round mechanics, and feature-specific payload and presentation remain explicit.

### R6 — Consolidate configuration and atomic persistence

**Evidence:** [duplicated settings fields and persistence](../../src/ui/settings.rs#L186), [edit handlers](../../src/ui/settings.rs#L223), [config loading/writing](../../src/ai/llm.rs#L137), [preset writing](../../src/ai/preset.rs#L249).

Tasks:

- [ ] Store a canonical `AiConfig` value in the settings model/service and expose field lenses as needed.
- [ ] Preserve autosave, debounce disk writes, and flush pending edits at close and before request configuration is consumed.
- [ ] Preserve request-time reloading of externally edited configuration through a clearly defined reload/flush policy.
- [ ] Keep provider-specific settings and temperature during every update.
- [ ] Create defaults only on `NotFound`; surface other read/parse failures while preserving the file.
- [ ] Share a small temporary-write-and-replace helper between config and preset storage, with platform-appropriate replacement behavior and failure cleanup.
- [ ] Show save failures and keep recoverable unsaved state.
- [ ] Inject storage paths/writers into tests rather than accessing personal settings.

Validation: debounce/flush behavior, externally edited config, independent provider credentials/models, invalid UTF-8, malformed JSON, permissions/read errors, replacement failure, and preservation of the previous file.

Acceptance: one canonical config value drives settings, failures are visible, and persistence cannot leave a partially written target file.

### R7 — Simplify UI builders and Audio Copy control flow

**Evidence:** [repeated dropdowns](../../src/ui/editor.rs#L317), [ADSR layouts](../../src/ui/editor.rs#L703), [knob gestures](../../src/ui/knob.rs#L205), [wheel handling](../../src/ui/knob.rs#L239), [local matching event](../../src/audio_copy/ui.rs#L265), [clip/stem state](../../src/audio_copy/ui.rs#L149).

Tasks:

- [ ] Create one typed enum dropdown with options, labels, selector, and width.
- [ ] Extract a shared ADSR control builder; keep the filter-envelope Amount control explicit.
- [ ] Extract named oscillator, filter, and envelope panel builders.
- [ ] Retain the existing shared oscillator section and generic knob cell.
- [ ] Add an idempotent knob drag-finish helper for mouse release, lost capture/focus, and destruction as supported by Vizia.
- [ ] Make reset/wheel actions respect an active drag gesture.
- [ ] Consume accumulated whole wheel steps consistently and preserve fractional remainders without depending on deferred live-value updates.
- [ ] Build tab buttons when definitions change and bind active styling without rebuilding the whole bar.
- [ ] Remove unused tab helpers/macros after checking their actual public use; retain dynamic behavior only where needed.
- [ ] Move long CSS strings into scoped assets, share palette values, and use consistent stylesheet-error handling.
- [ ] Move local analysis to a worker: capture the base preset at click time, analyze the stem, merge into that snapshot, and apply only a current result.
- [ ] Consider a shared mono-audio value for samples and validated sample rate, with duration derived from it.
- [ ] Derive lightweight stem display data rather than maintaining independently mutable copies where Vizia permits it.
- [ ] Simplify unused separator indirection while retaining ML selection and its user-visible fallback.

Validation: balanced gesture traces, batched wheel input, integer parameters, bounds/reset behavior, popup labels/closing, all existing controls, tab transitions, failed stylesheet handling, and local matching with concurrent parameter changes.

Acceptance: UI construction expresses composition clearly, heavy analysis runs outside event handling, and controls preserve automation behavior.

### R8 — Simplify fixed-size DSP state

**Evidence:** [voice fields and activity](../../src/dsp/voice.rs#L91), [oscillator storage](../../src/dsp/oscillator.rs#L10), [shared frame snapshot](../../src/dsp/voice.rs#L45), [voice pool](../../src/lib.rs#L27).

Tasks:

- [ ] Represent a voice's three oscillators as an array and loop over repeated reset/count/render operations.
- [ ] Replace fixed-capacity voice/unison vectors with fixed arrays where that makes initialization and bounds clearer.
- [ ] Centralize the voice and unison limits.
- [ ] Derive voice availability from envelope activity, removing redundant activity state.
- [ ] Group amplitude and filter envelope frame values into concrete ADSR frame values.
- [ ] Replace the oscillator's long positional argument list with a small typed controls value.
- [ ] Make parameter-to-frame conversion a clear adapter boundary while keeping frame construction allocation-free.
- [ ] Preserve render/summation order and numeric behavior during extraction.

Validation: sample comparisons, waveform landmarks, envelopes, velocity, reset/release, stealing, unison counts/normalization, filter envelopes, block-size independence, smoother advancement, and callback allocation guards.

Acceptance: repeated fixed-size state is represented directly, and structural cleanup preserves observable audio behavior.

### R9 — Optimize only against measured baselines

**Evidence:** [per-sample filter updates](../../src/dsp/voice.rs#L192), [filter coefficient calculation](../../src/dsp/filter.rs#L35), [unison detune computation](../../src/dsp/oscillator.rs#L80), [separation matrices](../../src/audio_copy/separate.rs#L131).

Tasks:

- [ ] Benchmark representative patches with 1 and 16 host voices, low and maximum unison, several sample rates, and active parameter smoothing/filter envelopes.
- [ ] Measure separation runtime and memory for short clips and 30-second clips at common and high sample rates.
- [ ] Cache unchanged filter coefficients or share frame-invariant calculations if profiling supports the benefit. Recompute whenever effective parameters change.
- [ ] Move common unison calculations to the narrowest shared scope compatible with per-oscillator/per-voice state.
- [ ] Evaluate half-spectrum storage and reconstruction of conjugate bins.
- [ ] Reuse FFT/scratch buffers and split STFT stages into named functions where useful.
- [ ] Preserve current frame/hop/band definitions and near-silent mask behavior. Do not assume the current masks are exact complements; their epsilon matters.
- [ ] Keep resampling changes, anti-aliasing, new waveforms, effects, and algorithm changes as separate proposals because they can change sound.

Memory context: for a 30-second, 192-kHz mono clip, the current full complex frames account for about 184 MB, three magnitude/mask arrays about 138 MB, and five reconstructed stems about 115 MB, before other buffers. These are size calculations, not a measured peak.

Acceptance: each optimization includes measured before/after cost and audio/separation parity evidence. Retain an optimization only when its benefit justifies its complexity.

### R10 — Update documentation and complete the migration

**Evidence:** [README](../../README.md), [CLAUDE.md](../../CLAUDE.md), [vendor patch documentation](../../vendor/README.md), [testing/release checks](../TESTING.md).

Tasks:

- [ ] Document final ownership: parameters, editor services, jobs, command execution, audio state, and persistence.
- [ ] Remove references to missing architecture documents and unused dependencies; update stale provider and feature descriptions.
- [ ] Separate unfinished product features from refactoring work.
- [ ] Document release bundling and supported platform checks consistently.
- [ ] Retain the vendored baseview patch and its rationale; review it through a separate upstream-maintenance task when necessary.
- [ ] Remove obsolete implementations, temporary compatibility paths, unused events/helpers, and stale comments.
- [ ] Resolve project-owned warnings; track upstream future-compatibility warnings separately with narrowly documented exceptions if required.
- [ ] Review whether each new helper reduces duplication or clarifies ownership, and collapse helpers that only add indirection.

Acceptance: documentation describes the code that ships, and every removed path has either a replacement or evidence that it was unused.

## 6. Intended Architecture

Keep one application/library package and `xtask`. Introduce focused modules only where they clarify ownership or remove repeated logic.

| Area | Owns | Boundary |
| --- | --- | --- |
| Host parameter definitions | Stable IDs, ranges, defaults, smoothing | Shared `SineParams` remains authoritative |
| Parameter access | Parsing, canonical mapping, one-shot gestures | Control-side commands; no DSP string lookup |
| Editor services | Runtime/client, settings, feature-model lifetime | One owner for each editor session |
| Feature models | Chat transcript, clip/stems, identified jobs | Survive tab view rebuilding |
| AI runner | HTTP/response/tool-round mechanics | Prepared messages in; structured outcomes out |
| Tool execution | Validated commands and confirmed outcomes | Host gesture path with cancellation/identity checks |
| Audio Copy processing | Decode, separate, analyze, audio payload | Workers return identified results |
| Preview audio state | Current buffer, cursor, playback generation | Callback consumes preallocated commands; reclamation outside audio |
| DSP | Oscillators, envelopes, filters, voices | Typed frame values and allocation-free processing |
| Storage | Config/preset file operations | Atomic replacement and test-injected paths |
| UI views/theme | Layout, controls, scoped styling | Bind existing models; do not own long-running jobs |

Avoid a separate authoritative parameter mirror, a broad provider/plugin registry, new subcrates solely for organization, or a general-purpose reflection framework. Prefer concrete types and a few shared helpers.

## 7. Suggested Delivery Sequence

| Change | Scope | Completion evidence |
| --- | --- | --- |
| 1 | Baseline fixtures, formatting, manifest/CI corrections | Existing tests pass; intended release profile verified |
| 2 | Preview handoff and reclamation | Fresh-thread and replacement allocation/deallocation checks pass |
| 3 | Stable models and identified jobs | Cancel/restart, late-result, tab-switch, and close regressions pass |
| 4 | Tool validation and applied-write semantics | Ordered write/read/save tests and host smoke checks pass |
| 5 | Shared parameter access | Independent 43-parameter compatibility and preset fixtures pass |
| 6 | Shared AI runner | Chat/cloud suites pass with preserved round limits and payloads |
| 7 | Config/preset persistence | Failure, atomic-save, autosave, and external-edit tests pass |
| 8 | UI helpers and worker-based local matching | Interaction traces, layout checks, and snapshot preservation pass |
| 9 | DSP representation cleanup | Before/after audio and callback safety checks pass |
| 10 | Selected measured optimizations | Recorded CPU/memory benefit and parity evidence |
| 11 | Final cleanup and documentation | No obsolete paths; final release smoke checks complete |

Merge independent changes separately. Within a behavior fix, add the regression that demonstrates the defect before replacing the implementation. Within a structural refactor, use the same fixtures before and after to isolate unintended changes.

## 8. Verification Strategy

### Automated checks

Run at appropriate change boundaries:

```sh
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked
```

Retain debug test coverage because the allocation guard is disabled in release under its current feature configuration. Check allocations and deallocations, with fixture setup outside the guarded callback. Use a subprocess/isolated executable where an intentional allocator violation would otherwise abort the whole test runner.

Use deterministic barriers and scripted delayed responses for concurrency tests. Avoid correctness assertions based solely on arbitrary sleeps. Give tests bounded timeouts so failures terminate clearly.

Maintain independent fixtures for parameter IDs, serialized formats, WAV encoding, and expected behavior. Do not generate both implementation and its expected output from the same catalog.

For numerical checks, distinguish structural refactors from deliberate numerical changes. Preserve exact output where feasible; use justified tolerances for platform-sensitive math and document any changed operation order. Existing energy/frequency relationships remain useful alongside before/after comparisons.

### Manual release checks

- [ ] Open the standalone application and load CLAP/VST3 in supported DAWs.
- [ ] Load an existing host project and confirm patch/automation compatibility.
- [ ] Play chords, overflow polyphony, release/choke/reset, change sample rate, and stop/restart processing.
- [ ] Verify keyboard audition alongside host MIDI on the same note.
- [ ] Drag, scroll, reset, type values, record automation, lose focus, and close/reopen the editor.
- [ ] Switch tabs during chat, upload, separation, and matching; confirm state is retained.
- [ ] Cancel and restart requests; confirm obsolete work cannot alter the patch.
- [ ] Confirm tool write/read/save ordering through actual host edits.
- [ ] Verify settings autosave, external configuration edits, preset save/load, and visible failures.
- [ ] Decode representative supported formats; separate, audition, replace buffers, stop/replay, and match locally.
- [ ] Exercise all configured providers, including audio-input models for cloud matching, using existing user credentials where authorized.
- [ ] Produce and load the intended release bundles on supported platforms.

## 9. Risks and Controls

| Risk | Control |
| --- | --- |
| Breaking host state/automation | Keep IDs and plugin identity fixed; use independent compatibility fixtures and existing-project smoke checks |
| Changing synthesis while simplifying loops | Preserve operation order and compare representative audio before/after |
| Freeing preview buffers in callback | Explicit retired-buffer ownership and callback deallocation checks |
| Stale jobs still emitting mutations | Reject operation identity at the mutation boundary, not only presentation events |
| Confusing event delivery with host application | Confirm observable application or report queued/timeout outcomes accurately |
| Losing configuration edits under debounce/reload | Define flush/reload ordering and test both UI and external-file edits |
| Changing inherited local-match parameters | Capture base preset at click time and apply identified results |
| Changing separation while reducing memory | Retain frame/hop/bands and near-silent math; validate reconstruction fixtures |
| Excessive abstraction | Require concrete reduction of duplicated behavior or clearer ownership for each new helper |
| Mixing upstream maintenance with refactoring | Retain lockfile/vendor patch; isolate dependency/toolchain updates |

## 10. Definition of Done

- [ ] Every existing feature remains available and every intentional behavior correction is documented.
- [ ] Host identity, all 43 parameter IDs, and saved formats remain compatible.
- [ ] Asynchronous work has explicit identity, ownership, cancellation, and shutdown behavior.
- [ ] Tab changes preserve feature state.
- [ ] Tool results distinguish queued work from confirmed application and reject malformed input before side effects.
- [ ] Preview playback has a verified allocator-free callback path, including replacement and reclamation.
- [ ] Settings and presets use reliable persistence with visible failures.
- [ ] Repeated parameter mappings, AI loops, and UI builders have been consolidated without creating a broader framework.
- [ ] Structural DSP changes preserve sound; optimizations have measured benefit and parity evidence.
- [ ] Formatting, regression tests, static checks, and relevant manual smoke checks pass.
- [ ] Release bundling selects the intended profile and the resulting plugins load successfully.
- [ ] Documentation matches the final implementation and obsolete paths are removed.

Success should be judged by fewer independently maintained definitions, fewer invalid states, clearer ownership, and stable behavior—not by a line-count target alone.
