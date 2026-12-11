# ToneMorph UI Polish Research

Date: 2026-06-10  
Scope: visual polish only (no DSP/feature changes). Current UI is a light lavender "glass" theme implemented in Vizia (`src/ui/glass.css`, `src/ui/editor.rs`, `src/ui/preset_browser.rs`, `src/ai/chat_ui.rs`, `src/audio_copy/ui.rs`).

## Sources reviewed (web)

Product / primary references:
- FabFilter Pro-Q 4 product + help (light, clarity-first pro UI): https://www.fabfilter.com/products/pro-q-4-equalizer-plug-in , https://www.fabfilter.com/help/pro-q/using/fullscreenandresize , https://www.fabfilter.com/help/pro-q/using/eqdisplay
- FabFilter Pro-Q 4 review (notes on modernized flat look, dense-but-readable controls): https://www.audiopluginguy.com/review-fabfilter-pro-q4
- Vital (light/clean synth UI, strong visual feedback, themes): https://vital.audio/ (product reference) and community/theme examples discussed at https://www.kvraudio.com/video/100-vital-presets-and-themes-2025-vitality-vol-10-25037
- Serum 2 / Xfer (visual feedback, drag/drop, polished graphics; cited as a benchmark in community): https://xferrecords.com/products/serum (product reference)
- Arturia Pigments (polished light-capable synth UI, strong hierarchy): https://www.arturia.com/products/software-instruments/pigments/overview (product reference)
- Kilohearts Phase Plant (modular clarity, consistent controls): https://kilohearts.com/products/phase_plant (product reference)
- Output Arcade 2 UI exploration (playable, clear layout): https://dribbble.com/shots/20355548-Output-Arcade-2
- iZotope Ozone (light/clean mastering panels, hierarchy): https://www.izotope.com/en/products/ozone.html (product reference)
- Ableton / Bitwig device aesthetic (flat, high-legibility, color-as-signal): https://www.ableton.com/en/live/ , https://www.bitwig.com/ (product references)

Design guidance / breakdowns:
- AudioTechHub, "How to design a VST plugin UI that actually sells" (macro hierarchy, 8px grid, one accent color, consistent knob sizes, tooltip/value clarity, lighting consistency): https://audiotechhub.com/blogs/vst-development/vst-plugin-ui-that-sells
- Vector DSP, "Audio Plugin UI Design Workflow: A 2026 Developer Guide" (signal-flow grouping, real-time feedback, contrast, resizable/scalable, keyboard/fine-adjust expectations): https://vector-dsp.com/blog/audio-plugin-ui-design-workflow
- Neumorphism/soft-UI guidance (use sparingly; contrast pitfalls, dual-shadow recipe): https://setproduct.com/blog/neumorphism-design-guide , https://stealthis.dev/r/style-neumorphism , https://anticode.dev/designs/neumorphism-ui-design
- Light-theme contrast/shadow restraint: https://medium.com/design-bootcamp/how-i-design-light-theme-ui-2bb7961f5ed6
- Community sentiment on readable/pro GUI (FabFilter/Valhalla/Tokyo Dawn praised for clarity and feedback): https://gearspace.com/board/music-computers/1144491-your-opinion-what-plugins-have-best-gui.html , https://www.kvraudio.com/forum/viewtopic.php?t=589497

> Note: some community/forum pages are opinionated and partially paywalled/JS-heavy; they were used for triangulation, not as sole authority. Product pages were used to confirm real shipping visual language.

## What makes the best-regarded plugin UIs look "polished"

### 1. A deliberate type scale and typography rules
- **Few sizes, strict roles.** Common pattern: brand/title (18-24), section title (12-14 semibold), label (10-12), value/caption (10-11), micro/meta (9-10). Polished UIs do not mix many arbitrary sizes (AudioTechHub: "labels always same weight/case").
- **High-contrast text on light surfaces.** Body/label text stays near charcoal/navy (not mid-gray on gray). Light themes fail when text is low-contrast "soft UI" gray (anticode/setproduct note: keep body contrast strong; don't let aesthetics override legibility).
- **Numeric values are first-class.** FabFilter/Serum-style UIs show exact values near controls and make readout stable; knobs feel "instrument grade" when value typography is aligned and tabular-feeling.
- **Case discipline.** One style for section labels (e.g. all-caps small tracking OR Title Case) and one for control labels; never mixed ad hoc.

### 2. Spacing grid and alignment
- **A visible rhythm (4/8px grid).** AudioTechHub calls out 8px vertical rhythm; the effect is subconscious "tightness". Card padding, row gaps, and knob-to-label gaps should snap to a small set (4/8/12/16/24).
- **Consistent gutters.** Same outer margin around the content, same gap between cards, same internal card padding. Current ToneMorph uses 10/12/16px mixed in a few places; normalizing this is a big polish win.
- **Alignment over decoration.** Controls line up across columns/cards; labels share baselines; value readouts sit on a consistent line under knobs.

### 3. Contrast and color system (especially for light themes)
- **Off-white, not pure white; tinted neutrals, not dead gray.** Light pro UIs (FabFilter, iZotope-ish panels, Arturia light modes) use cool/warm tinted surfaces so white controls pop without glare.
- **One accent color family + semantic colors.** AudioTechHub: "Color is a scarce resource. You get one accent color." Use accent for active/selected/focus; use muted semantic hues only where meaning exists (record = red, warning = amber). ToneMorph currently has purple + pink + cyan + green + rose + indigo accents competing.
- **Accent carries state, not decoration.** Active tab, active toggle, focused input, selected stem/row, and playhead share one accent logic.
- **Light-theme depth comes from borders + soft shadow, not heavy blur.** Neumorphism's dual-shadow is easy to overdo and hurts contrast; modern polished light UIs prefer a crisp 1px border, very soft ambient shadow, and slight surface tint separation.

### 4. Control styling (knobs/sliders/toggles)
- **Consistent control geometry.** 1-2 knob sizes max (AudioTechHub). Same arc thickness, same pointer language, same value placement.
- **Clear active arc / track.** The "how much" must read at a glance (arc + dot/endcap). Inactive track low-contrast; active track in accent.
- **Slider tracks with visible fill + handle.** Current sliders need a more obvious filled range and a confident thumb.
- **Toggles read as toggles.** On/off state must be unmistakable without color alone (position/label + color). Current FX toggle is good in intent; can be crisper.
- **Dropdowns/menus feel native to the same system.** Same radius, border, hover, and typography as the rest of the UI (current dropdown is close but a bit generic).

### 5. Depth, surfaces, and "glass" used carefully
- **Layer model:** background -> panel/card -> control surface -> active/overlay. Each layer a small, consistent step in luminance.
- **Soft, directional shadow (one light direction).** AudioTechHub: inconsistent lighting reads amateur. Pick top-left light and keep it everywhere.
- **Borders define edges on light themes.** A subtle cool border (#d7d2e8-ish) often does more than blur. (Vizia note: real backdrop blur is not a portable assumption; mockups may fake it, implementation should rely on tint/border/shadow.)
- **Avoid "muddy translucency".** Current cards use semi-transparent fills over a busy gradient; can look washed. Polished version either uses calmer background or more opaque cards.

### 6. Visualizers and data graphics (waveform/filter/response)
- **Visualizers are functional, not decorative.** FabFilter: graph is the work surface (interactive, readable). Serum/Vital: oscillator/filter visuals teach and confirm.
- **High-contrast drawing on a quiet plot area.** Plot background slightly recessed; gridlines sparse and low-contrast; curve/trace bright and singular.
- **Filter response should read like a tool.** Clear axes/labels, gentle grid, one response curve, subtle fill under curve optional; cutoff/resonance change should be obvious.
- **Waveform should show selection/trim clearly.** Audio Copy waveform needs: clear playhead, trim handles/overlay, stem/source color coding, and enough contrast to read at small size.

### 7. Information density and hierarchy
- **Top-level = what you touch most.** Macro/primary controls prominent; secondary in subpanels/tabs (AudioTechHub macro principle, applies to layout too).
- **Group by signal flow / task.** Oscillators -> filter/drive -> envelopes -> output/voice is natural. Effects grouped as cards is good; keep order meaningful.
- **Progressive disclosure.** "Tone/Unison" subtab is good. Keep advanced details tucked but discoverable.
- **Status/feedback near the action.** AI status, record state, stem readiness, preset load result should be visible but not shouting.

## Light-theme techniques (specific)

1. **Background:** use a calm tinted base (lavender-gray / linen / cool paper) with *low-contrast* gradient (or none). Avoid high-saturation multi-stop gradients behind translucent cards (reduces text contrast).
2. **Card surfaces:** #FAFAFF / #F6F5FB range, 85-96% opaque, 1px border, radius 10-14px, soft shadow `0 1px 2px rgba(30,20,60,0.06), 0 6px 16px rgba(30,20,60,0.06)`.
3. **Text:** primary `#231B3A`-`#2B2440`, secondary `#5E5672`, disabled `#8A8498`; verify >=4.5:1 for labels/values.
4. **Accent:** pick one main (e.g. violet `#6D4FC4` for current identity, or teal/blue for alternatives) + one warm semantic for record/danger. Use accent for active tab, active toggle, slider fill, knob arc, selected row.
5. **Inputs:** white or very light fill, clear border, strong focus ring in accent tint.
6. **Chips/buttons:** secondary = pale tinted surface + border; primary = solid accent with white text; destructive/record = red tint but readable.
7. **Data viz:** plot bg `#F1EFF8`, grid `#DCD7EA` at low opacity, curve in accent/dark ink; playhead in accent; trim mask in dark overlay (10-18%).
8. **Avoid pure neumorphism.** Keep the soft feel, but add explicit borders and real contrast so controls don't disappear.

## ToneMorph-specific issues (from current code)

Reference points: `src/ui/glass.css`, `src/ui/editor.rs`, `src/ui/preset_browser.rs`, `src/ai/chat_ui.rs`, `src/audio_copy/ui.rs`.

1. **Background is too loud for translucent cards.** `root` uses a saturated 6-stop purple/cyan/pink gradient; combined with `rgba(...,0.48)` cards and white borders, text/controls sit on shifting color. -> Calm the base or make cards more opaque.
2. **Type scale is inconsistent.** Title 25px, card title 17px, labels 12px, knob labels 10px, meter 10px, but chat uses 12/11/10/9px mix and different families/weights by area. -> Define tokens: display/section/label/value/meta.
3. **Competing accent colors.** Oscillators use per-color accents (indigo/rose/purple) plus FX accents (rose/cyan/emerald/indigo/purple) plus active tab purple. Pretty but noisy. -> One UI accent + one "signal" color per module max, or keep module hues but mute them and unify interaction accent.
4. **Card hierarchy is flat.** Every `.glass-card` looks identical; the filter (with graph) and the envelope panel don't read as "primary work surfaces" vs. oscillator cards. -> Vary size/weight subtly (primary card = slightly stronger header/plot).
5. **Knob readability.** 28px knob (`ParamKnob::new(...).size(Pixels(28.0))`) with 10px label+value is compact but a bit fiddly visually; value contrast/spacing could be stronger. -> Slightly larger knob (32-36px visual), clearer arc, value directly under with consistent width.
6. **Slider rows feel utilitarian.** `slider_row` has plain label + slider + value; track/fill/thumb styling is not defined in glass.css (may fall back). -> Explicit slider styling: filled track, clear thumb, aligned numeric column.
7. **Tab bar is good but heavy.** Active pill is strong (good); bar could align to grid and use consistent padding/iconography-less labels with better spacing.
8. **Preset browser is functional but visually "other".** Search/button/list styles are close but slightly different radii/padding than synth cards. -> Reuse same tokens (input, button, row, selected state).
9. **AI chat styling is decent but detached.** Different background (`#eeeafa`), different border/radius language, purple user bubble is fine but overall feels like a separate app. -> Share surface/border/text tokens; keep chat identity via message bubbles only.
10. **Audio Copy panel has the same split.** Wave card/meta/buttons read as a different mini-design system. -> Same card/input/button tokens; make waveform plot the hero with clear trim/playhead.
11. **Status/error text is small and easy to miss.** 10px gray statuses compete with labels. -> Reserve a status row with icon/color semantics (info/working/error) and slightly stronger contrast.
12. **Visual polish details missing.** No consistent focus/hover states across all controls; no clear disabled state styling; meter caption/value treatment is plain.

## Concrete change list for ToneMorph (implementation-ready)

### Design tokens (add as CSS vars/comments or a single source of truth)
- Spacing: 4 / 8 / 12 / 16 / 24.
- Radii: 6 (control), 10 (inner panel), 14 (card), 999 (pill).
- Colors (light lavender direction, polished): bg `#D9D7EE` calm gradient -> `#E3E1F4`/`#D6D8F2`; card `#F7F6FC`; card-border `#FFFFFF` + `#D8D3EA`; text `#241C3D` / `#5A5470`; accent `#6A4BC3`; accent-soft `#E7E1F8`; danger `#C04A5A`.
- Type: title 22/700, section 13/700, label 11/500, value 10/500, meta 10/400.

### Layout / structure
- Normalize header grid: left title, center tab bar, right transport/meter/settings aligned on one baseline; same height/padding.
- Make outer content margin/gap consistent (16px outer, 12px card gap).
- Give Filter and Envelopes slightly stronger "primary panel" treatment (title row + plot area + control row clearly separated).
- Keep oscillator 3-column layout but equalize internal spacing and align Tone/Unison tab bars.

### Components
- **Knobs:** increase to 32px, unify arc color to accent (or muted per-osc with unified active state), add clearer pointer/endcap, value in mono-like/tabular alignment.
- **Sliders:** define track, filled range, thumb, hover/focus; align value column width.
- **Dropdowns/buttons:** unify height (26-28px), radius, border, hover.
- **Tabs:** unify active pill style (header tabs + inner Tone/Unison tabs share logic, different size).
- **Toggle:** keep pill but add stronger off/on contrast and focus state.
- **Meter:** frame it as a small instrument (labeled scale, clearer bar), keep adjacent to audition controls.

### Panels
- **Synth:** calm background; osc cards with subtle module tint only on tiny accents/graph stroke; filter graph with grid/labels and response fill; ADSR graph with readable axes.
- **Effects:** 5 cards consistent; per-effect accent reduced to icon/knob arc tint, shared toggle style.
- **Presets:** same card/input/button tokens; selected row/hover clearer; metadata chips subdued.
- **AI Assist:** same shell; chat bubbles preserved; "You / ToneMorph" labels and timestamps/meta spacing tightened; input row and action menu aligned.
- **Audio Copy:** waveform as primary surface with trim region, playhead, time labels; transport/engine buttons grouped; stem rows as clear list items.

### Vizia implementation constraints (for later)
- **No CSS grid** in Vizia's supported subset; use HStack/VStack/flex-like sizing already used in code.
- **Single timer only.** Any animation (meter, playhead, recording pulse) must share the existing header meter tick / one scheduler (noted in `CLAUDE.md` / project instructions).
- **No real backdrop blur dependency.** Use opaque/tinted surfaces + borders + shadows. Mockups may fake blur visually, but production should not rely on it.
- **Avoid new allocs in audio path** (not UI-related here, but keep in mind when adding visual state).
- **Stylesheet hot path:** Vizia can re-apply styles; keep selectors simple and class-based (`glass.css` pattern).

## Direction cues for the mockups

- **Direction A (clean studio / "Linen")**: calm off-white, minimal shadow, teal accent, FabFilter/iZotope clarity.
- **Direction B (refined aurora / "Polished Glass")**: evolved current lavender identity, but calmer gradient, more opaque cards, stronger type/contrast, unified accent.
- **Direction C (instrument panel / "Paper + Ink")**: bright paper background, crisp borders, bolder violet/indigo accent, slightly denser/pro layout, Ableton-device meets modern synth.

Each direction should prove the same layout can feel premium with disciplined tokens, not more effects.
