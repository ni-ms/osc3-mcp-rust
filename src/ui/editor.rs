use super::graph::{Graph, db_norm, freq_norm};
use super::settings::{self, SETTINGS_CSS};
use super::{Meter, ParamKnob, PeakMeter, TabDefinition, TabSwitcher};
use crate::parameter_access::emit_set;
use crate::{AdsrParams, FilterMode, OscillatorParams, SineParams, Waveform};
use nice_plug::prelude::{BoolParam, Enum, EnumParam, Param};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use vizia_plug::vizia::prelude::*;
use vizia_plug::widgets::param_base::ParamWidgetBase;
use vizia_plug::{ViziaState, ViziaTheming, create_vizia_editor};

struct ColorPalette;
impl ColorPalette {
    pub const FILTER_ACCENT: Color = Color::rgb(75, 99, 214); // Indigo
    pub const OSC1: Color = Color::rgb(75, 99, 214);
    pub const OSC2: Color = Color::rgb(212, 106, 90);
    pub const OSC3: Color = Color::rgb(31, 165, 138);
    pub const ENV_AMP: Color = Color::rgb(75, 99, 214);
    pub const ENV_FILTER: Color = Color::rgb(31, 165, 138);
    pub const TEXT_MED: Color = Color::rgb(132, 139, 154);
}

/// Per-oscillator knob accent classes (defined in `knob::KNOB_CSS`).
const ACCENT_FILTER: &str = "accent-indigo";
const ACCENT_DEFAULT: &str = "accent-indigo";
const ACCENT_TEAL: &str = "accent-teal";
/// Per-effect knob accents, reusing the same `knob::KNOB_CSS` classes.
const ACCENT_FX_DIST: &str = "accent-rose";
const ACCENT_FX_FLANGER: &str = "accent-teal";
const ACCENT_FX_CHORUS: &str = "accent-teal";
const ACCENT_FX_DELAY: &str = "accent-indigo";
const ACCENT_FX_REVERB: &str = "accent-indigo";

#[derive(Lens)]
struct Data {
    sample_rate: Arc<AtomicU32>,
    params: Arc<SineParams>,
}

impl Model for Data {}

pub(crate) fn default_state() -> Arc<ViziaState> {
    ViziaState::new(|| (960, 640))
}

fn waveform_to_str(w: &Waveform) -> &'static str {
    match w {
        Waveform::Sine => "Sine",
        Waveform::Square => "Square",
        Waveform::Triangle => "Triangle",
        Waveform::Sawtooth => "Sawtooth",
    }
}

fn filter_mode_to_str(mode: &FilterMode) -> &'static str {
    match mode {
        FilterMode::LowPass => "Low Pass",
        FilterMode::HighPass => "High Pass",
        FilterMode::BandPass => "Band Pass",
        FilterMode::Notch => "Notch",
    }
}

fn enum_dropdown<T: Enum + PartialEq + Copy + Send + Sync + 'static>(
    cx: &mut Context,
    map: impl Fn(&SineParams) -> &EnumParam<T> + Copy + Send + Sync + 'static,
    options: &'static [T],
    label: fn(&T) -> &'static str,
    width: f32,
) {
    Dropdown::new(
        cx,
        {
            move |cx| {
                Button::new(cx, |cx| {
                    HStack::new(cx, move |cx| {
                        Label::new(
                            cx,
                            Data::params.map(move |p| label(&map(p).value()).to_owned()),
                        )
                        .font_size(10.0);
                        Label::new(cx, "▼")
                            .font_size(8.0)
                            .color(ColorPalette::TEXT_MED);
                    })
                    .gap(Pixels(6.0))
                    .alignment(Alignment::Center)
                    .padding_left(Pixels(10.0))
                    .padding_right(Pixels(10.0))
                })
                .class("dropdown-trigger")
                .width(Pixels(width))
                .height(Pixels(26.0))
                .on_press(move |cx| cx.emit(PopupEvent::Switch));
            }
        },
        move |cx| {
            VStack::new(cx, |cx| {
                for &option in options {
                    Button::new(cx, |cx| Label::new(cx, label(&option)))
                        .class("dropdown-option")
                        .width(Stretch(1.0))
                        .height(Pixels(24.0))
                        .on_press({
                            move |cx| {
                                let p_arc = Data::params.get(cx);
                                let p = map(&p_arc);
                                emit_set(p, option, &mut |event| cx.emit(event));
                                cx.emit(PopupEvent::Close);
                            }
                        });
                }
            })
            .class("dropdown-list")
            .height(Auto);
        },
    )
    .class("synth-dropdown")
    .show_arrow(false)
    .placement(Placement::Bottom);
}

fn knob_cell(
    cx: &mut Context,
    label: &str,
    accent: &str,
    map: impl Fn(&Arc<SineParams>) -> &nice_plug::prelude::FloatParam + Copy + 'static,
) {
    VStack::new(cx, |cx| {
        ParamKnob::new(cx, Data::params, map)
            .size(Pixels(34.0))
            .class(accent);
        Label::new(cx, label).class("knob-label");
        Label::new(
            cx,
            ParamWidgetBase::make_lens(Data::params, map, |p| {
                if p.unit() == " s" {
                    format!("{:.3} s", p.value())
                } else {
                    p.normalized_value_to_string(p.modulated_normalized_value(), true)
                }
            }),
        )
        .class("knob-value");
    })
    .class("knob-stack");
}

/// A glass-card header: title on the left, controls on the right, one row high.
fn card_header(cx: &mut Context, title: &str, controls: impl FnOnce(&mut Context)) {
    HStack::new(cx, |cx| {
        // vizia has no text-transform; uppercase here.
        Label::new(cx, &title.to_uppercase()).class("glass-title");
        Element::new(cx).width(Stretch(1.0));
        controls(cx);
    })
    .class("card-header");
}

fn slider_row<P: Param + 'static>(
    cx: &mut Context,
    label: &str,
    accent: Color,
    map: impl Fn(&Arc<SineParams>) -> &P + Copy + 'static,
) {
    HStack::new(cx, |cx| {
        Label::new(cx, label).width(Pixels(76.0));
        super::slider::ParamSlider::new(cx, Data::params, map)
            .width(Stretch(1.0))
            .height(Pixels(20.0))
            .color(accent);
        Label::new(
            cx,
            ParamWidgetBase::make_lens(Data::params, map, |p| {
                p.normalized_value_to_string(p.modulated_normalized_value(), true)
            }),
        )
        .width(Pixels(72.0))
        .text_align(TextAlign::Right);
    })
    .class("slider-row")
    .height(Pixels(20.0))
    .gap(Pixels(4.0))
    .alignment(Alignment::Center);
}

fn glass_oscillator(
    cx: &mut Context,
    title: &str,
    accent: Color,
    osc: fn(&SineParams) -> &OscillatorParams,
) {
    VStack::new(cx, |cx| {
        card_header(cx, title, |cx| {
            enum_dropdown(
                cx,
                move |p| &osc(p).waveform,
                &[
                    Waveform::Sine,
                    Waveform::Sawtooth,
                    Waveform::Square,
                    Waveform::Triangle,
                ],
                waveform_to_str,
                96.0,
            );
        });
        let inputs = Data::params.map(move |p| {
            let osc = osc(p);
            (
                osc.waveform.value().to_index(),
                osc.phase.value(),
                osc.gain.modulated_normalized_value(),
                osc.frequency.value()
                    * 2.0_f32.powf(osc.octave.value() as f32 + osc.detune.value() / 1200.0),
            )
        });
        Binding::new(cx, inputs, move |cx, inputs| {
            let (wave, phase, gain, hz) = inputs.get(cx);
            let paths = (0..9)
                .map(|layer| {
                    Graph::curve(|x| {
                        let cycles = x * (hz * 0.004).clamp(0.25, 12.0) + phase;
                        let sample = crate::dsp::oscillator::UnisonOscillator::generate_waveform(
                            Waveform::from_index(wave),
                            cycles * std::f32::consts::TAU,
                        );
                        0.62 - sample * (0.15 + 0.16 * gain) - layer as f32 * 0.03
                    })
                })
                .collect();
            Graph::show_osc(cx, paths, accent, 52.0, hz);
        });
        TabSwitcher::build(
            cx,
            vec![
                TabDefinition::new("tone", "Tone").with_width(72.0),
                TabDefinition::new("unison", "Unison").with_width(72.0),
            ],
            move |cx, id, _| {
                if id == "tone" {
                    slider_row(cx, "Frequency", accent, move |p| &osc(p).frequency);
                    slider_row(cx, "Octave", accent, move |p| &osc(p).octave);
                    slider_row(cx, "Phase", accent, move |p| &osc(p).phase);
                    slider_row(cx, "Gain", accent, move |p| &osc(p).gain);
                    slider_row(cx, "Detune", accent, move |p| &osc(p).detune);
                } else {
                    slider_row(cx, "Voices", accent, move |p| &osc(p).unison_voices);
                    slider_row(cx, "Detune", accent, move |p| &osc(p).unison_detune);
                    slider_row(cx, "Blend", accent, move |p| &osc(p).unison_blend);
                    slider_row(cx, "Spread", accent, move |p| &osc(p).unison_spread);
                    slider_row(cx, "Volume", accent, move |p| &osc(p).unison_volume);
                }
            },
        );
    })
    .class("glass-card");
}

fn oscillator_panel(cx: &mut Context) {
    HStack::new(cx, |cx| {
        glass_oscillator(cx, "Oscillator 1", ColorPalette::OSC1, |p| &p.osc1);
        glass_oscillator(cx, "Oscillator 2", ColorPalette::OSC2, |p| &p.osc2);
        glass_oscillator(cx, "Oscillator 3", ColorPalette::OSC3, |p| &p.osc3);
    })
    .gap(Pixels(10.0))
    .height(Pixels(268.0));
}

fn filter_panel(cx: &mut Context) {
    let rate = Data::sample_rate.get(cx);
    VStack::new(cx, |cx| {
        card_header(cx, "Filter", |cx| {
            enum_dropdown(
                cx,
                |p| &p.filter.mode,
                &[
                    FilterMode::LowPass,
                    FilterMode::HighPass,
                    FilterMode::BandPass,
                    FilterMode::Notch,
                ],
                filter_mode_to_str,
                108.0,
            );
        });
        Binding::new(
            cx,
            Data::params.map(move |p| {
                (
                    p.filter.mode.value().to_index(),
                    p.filter.cutoff.value(),
                    p.filter.resonance.value(),
                    rate.load(Ordering::Relaxed),
                )
            }),
            |cx, inputs| {
                let (mode, cutoff, resonance, rate) = inputs.get(cx);
                let rate = f32::from_bits(rate);
                let mut filter = crate::dsp::filter::BiquadFilter::new(rate);
                filter.set_coefficients(FilterMode::from_index(mode), cutoff, resonance);
                let min_hz = 20.0_f32;
                let top = 20000.0_f32.min(rate * 0.49);
                let db_min = -30.0_f32;
                let db_max = 12.0_f32;
                let curve = Graph::curve(|x| {
                    let hz = min_hz * (top / min_hz).powf(x);
                    let db = filter.magnitude_db(hz);
                    1.0 - db_norm(db.clamp(db_min, db_max), db_min, db_max)
                });
                let cutoff_db = filter.magnitude_db(cutoff.clamp(min_hz, top));
                Graph::show_filter(
                    cx,
                    curve,
                    ColorPalette::FILTER_ACCENT,
                    82.0,
                    min_hz,
                    top,
                    cutoff.clamp(min_hz, top),
                    cutoff_db,
                );
            },
        );
        HStack::new(cx, |cx| {
            knob_cell(cx, "Cutoff", ACCENT_FILTER, |p| &p.filter.cutoff);
            knob_cell(cx, "Resonance", ACCENT_FILTER, |p| &p.filter.resonance);
            knob_cell(cx, "Drive", ACCENT_FX_DIST, |p| &p.filter.drive);
        })
        .alignment(Alignment::Center)
        .gap(Pixels(32.0));
    })
    .class("glass-card")
    .height(Stretch(1.0));
}

fn envelope_panel(cx: &mut Context) {
    VStack::new(cx, |cx| {
        card_header(cx, "Envelopes", |_| {});
        TabSwitcher::build(
            cx,
            vec![
                TabDefinition::new("amp", "Amp").with_width(60.0),
                TabDefinition::new("filter_env", "Filter").with_width(60.0),
            ],
            |cx, id, _| {
                let filter = id == "filter_env";
                let env: fn(&SineParams) -> &AdsrParams = if filter {
                    |p| &p.filter_env
                } else {
                    |p| &p.adsr
                };
                Binding::new(
                    cx,
                    Data::params.map(move |p| {
                        let e = env(p);
                        (
                            e.attack.value(),
                            e.decay.value(),
                            e.sustain.value(),
                            e.release.value(),
                        )
                    }),
                    move |cx, inputs| {
                        let (a, d, s, r) = inputs.get(cx);
                        // Sustain has no fixed duration. Show a held note between decay and release.
                        let hold = (a + d + r) * 0.25;
                        let curve = Graph::curve(|x| {
                            let t = x * (a + d + hold + r);
                            let level = if t < a {
                                1.0 - (-5.0 * t / a).exp()
                            } else if t < a + d {
                                s + (1.0 - s) * (-5.0 * (t - a) / d).exp()
                            } else if t < a + d + hold {
                                s
                            } else {
                                s * (-5.0 * (t - a - d - hold) / r.max(1e-6)).exp()
                            };
                            0.94 - 0.88 * level
                        });
                        let env_color = if filter { ColorPalette::ENV_FILTER } else { ColorPalette::ENV_AMP };
                        Graph::show_adsr(cx, curve, env_color, 52.0, a, d, hold, r, s);
                    },
                );
                HStack::new(cx, |cx| {
                    let accent = if filter { ACCENT_TEAL } else { ACCENT_DEFAULT };
                    envelope_knobs(cx, accent, env);
                    if filter {
                        knob_cell(cx, "Amount", ACCENT_TEAL, |p| &p.filter.env_amount);
                    }
                })
                .alignment(Alignment::Center)
                .gap(Pixels(10.0));
            },
        );
    })
    .class("glass-card")
    .height(Stretch(1.0));
}

fn envelope_knobs(cx: &mut Context, accent: &str, env: fn(&SineParams) -> &AdsrParams) {
    knob_cell(cx, "ATTACK", accent, move |p| &env(p).attack);
    knob_cell(cx, "DECAY", accent, move |p| &env(p).decay);
    knob_cell(cx, "SUSTAIN", accent, move |p| &env(p).sustain);
    knob_cell(cx, "RELEASE", accent, move |p| &env(p).release);
}

/// Horizontal row of effect knobs.
fn fx_knobs(cx: &mut Context, content: impl FnOnce(&mut Context)) {
    HStack::new(cx, content).class("fx-knobs");
}

/// A clickable ON/OFF pill bound to a `BoolParam`.
///
/// Like the other parameter widgets, the label and `on` class are updated when
/// the pill is pressed; they do not observe host automation while the editor is
/// open.
fn effect_toggle(
    cx: &mut Context,
    map: impl Fn(&Arc<SineParams>) -> &BoolParam + Copy + Send + Sync + 'static,
) {
    let on = map(&Data::params.get(cx)).value();
    Label::new(cx, if on { "ON" } else { "OFF" })
        .class("fx-toggle")
        .toggle_class("on", on)
        .cursor(CursorIcon::Hand)
        .on_press(move |cx| {
            let params = Data::params.get(cx);
            let param = map(&params);
            let next = !param.value();
            emit_set(param, next, &mut |event| cx.emit(event));
            cx.set_text(if next { "ON" } else { "OFF" });
            cx.toggle_class("on", next);
        });
}

/// One glass card per effect: title, bypass toggle, then the effect's knobs.
fn effect_card(
    cx: &mut Context,
    title: &str,
    on: impl Fn(&Arc<SineParams>) -> &BoolParam + Copy + Send + Sync + 'static,
    knobs: impl FnOnce(&mut Context),
) {
    VStack::new(cx, move |cx| {
        card_header(cx, title, |cx| effect_toggle(cx, on));
        knobs(cx);
    })
    .class("glass-card")
    .class("fx-card")
    .width(Stretch(1.0));
}

fn distortion_card(cx: &mut Context) {
    effect_card(
        cx,
        "Distortion",
        |p| &p.effects.dist_on,
        |cx| {
            fx_knobs(cx, |cx| {
                knob_cell(cx, "DRIVE", ACCENT_FX_DIST, |p| &p.effects.dist_drive);
                knob_cell(cx, "MIX", ACCENT_FX_DIST, |p| &p.effects.dist_mix);
            });
        },
    );
}

fn flanger_card(cx: &mut Context) {
    effect_card(
        cx,
        "Flanger",
        |p| &p.effects.flanger_on,
        |cx| {
            fx_knobs(cx, |cx| {
                knob_cell(cx, "RATE", ACCENT_FX_FLANGER, |p| &p.effects.flanger_rate);
                knob_cell(cx, "DEPTH", ACCENT_FX_FLANGER, |p| &p.effects.flanger_depth);
                knob_cell(cx, "FEEDBACK", ACCENT_FX_FLANGER, |p| {
                    &p.effects.flanger_feedback
                });
                knob_cell(cx, "MIX", ACCENT_FX_FLANGER, |p| &p.effects.flanger_mix);
            });
        },
    );
}

fn chorus_card(cx: &mut Context) {
    effect_card(
        cx,
        "Chorus",
        |p| &p.effects.chorus_on,
        |cx| {
            fx_knobs(cx, |cx| {
                knob_cell(cx, "RATE", ACCENT_FX_CHORUS, |p| &p.effects.chorus_rate);
                knob_cell(cx, "DEPTH", ACCENT_FX_CHORUS, |p| &p.effects.chorus_depth);
                knob_cell(cx, "MIX", ACCENT_FX_CHORUS, |p| &p.effects.chorus_mix);
            });
        },
    );
}

fn delay_card(cx: &mut Context) {
    effect_card(
        cx,
        "Delay",
        |p| &p.effects.delay_on,
        |cx| {
            fx_knobs(cx, |cx| {
                knob_cell(cx, "TIME", ACCENT_FX_DELAY, |p| &p.effects.delay_time);
                knob_cell(cx, "FEEDBACK", ACCENT_FX_DELAY, |p| {
                    &p.effects.delay_feedback
                });
                knob_cell(cx, "MIX", ACCENT_FX_DELAY, |p| &p.effects.delay_mix);
            });
        },
    );
}

fn reverb_card(cx: &mut Context) {
    effect_card(
        cx,
        "Reverb",
        |p| &p.effects.reverb_on,
        |cx| {
            fx_knobs(cx, |cx| {
                knob_cell(cx, "SIZE", ACCENT_FX_REVERB, |p| &p.effects.reverb_size);
                knob_cell(cx, "DAMP", ACCENT_FX_REVERB, |p| &p.effects.reverb_damp);
                knob_cell(cx, "MIX", ACCENT_FX_REVERB, |p| &p.effects.reverb_mix);
            });
        },
    );
}

/// The Effects main tab: one card per effect in the chain.
fn effects_panel(cx: &mut Context) {
    VStack::new(cx, |cx| {
        HStack::new(cx, |cx| {
            distortion_card(cx);
            flanger_card(cx);
        })
        .gap(Pixels(10.0));
        HStack::new(cx, |cx| {
            chorus_card(cx);
            delay_card(cx);
            reverb_card(cx);
        })
        .gap(Pixels(10.0));
    })
    .gap(Pixels(10.0));
}

pub(crate) fn create(
    params: Arc<SineParams>,
    peak: Arc<PeakMeter>,
    sample_rate: Arc<AtomicU32>,
    preview: Arc<crate::audio_copy::PreviewPlayer>,
    audition_note: Arc<super::keyboard::AuditionNote>,
) -> Option<vizia_plug::ViziaEditor> {
    let editor_state = params.editor_state.clone();
    create_vizia_editor(editor_state, ViziaTheming::Custom, move |cx, _| {
        cx.add_stylesheet(super::knob::KNOB_CSS).ok();
        cx.add_stylesheet(super::meter::METER_CSS).ok();
        cx.add_stylesheet(super::tab_switcher::TABSWITCHER_THEME)
            .ok();
        cx.add_stylesheet(crate::ai::chat_ui::CHAT_STYLES).ok();
        cx.add_stylesheet(crate::audio_copy::AUDIO_COPY_STYLES).ok();
        cx.add_stylesheet(SETTINGS_CSS).ok();
        cx.add_stylesheet(include_str!("glass.css"))
            .expect("Glass stylesheet");

        Data {
            sample_rate: sample_rate.clone(),
            params: params.clone(),
        }
        .build(cx);

        // Shared AI settings (API key / model), reachable from the header gear
        // and loaded on demand by the AI Assist and Audio Copy features.
        settings::build_settings_model(cx);

        let services = Arc::new(crate::jobs::EditorServices::default());
        crate::ai::chat_ui::ChatState::new(params.clone(), services.clone()).build(cx);
        crate::audio_copy::ui::AudioCopyState::new(params.clone(), preview.clone(), services)
            .build(cx);
        crate::ui::preset_browser::PresetBrowserState::new(params.clone()).build(cx);
        let meter = peak.clone();
        let audition_note = audition_note.clone();

        VStack::new(cx, move |cx| {
            let main_tabs = vec![
                TabDefinition::new("synth", "Synth").with_width(70.0),
                TabDefinition::new("effects", "Effects").with_width(84.0),
                TabDefinition::new("presets", "Presets").with_width(84.0),
                TabDefinition::new("ai", "AI Assist").with_width(96.0),
                TabDefinition::new("audio_copy", "Audio Copy").with_width(108.0),
            ];

            super::tab_switcher::TabSwitcherData::new(main_tabs).build(cx);
            HStack::new(cx, move |cx| {
                HStack::new(cx, |cx| {
                    Label::new(cx, "TONE").class("app-title");
                    Label::new(cx, "MORPH").class("app-title").class("app-title-accent");
                })
                .width(Auto)
                .min_width(Pixels(0.0))
                .gap(Pixels(0.0));

                TabSwitcher::bar(cx);

                Element::new(cx).width(Stretch(1.0)).min_width(Pixels(0.0));

                HStack::new(cx, move |cx| {
                    HStack::new(cx, move |cx| {
                        Label::new(cx, "OUTPUT").class("meter-label");
                        Meter::new(cx, meter.clone())
                            .width(Pixels(224.0))
                            .height(Pixels(14.0));
                    })
                    .class("meter-block");
                    settings::settings_button(cx);
                })
                .class("header-right");
            })
            .class("header")
            .height(Pixels(52.0))
            .padding_left(Pixels(18.0))
            .padding_right(Pixels(18.0))
            .padding_top(Pixels(10.0))
            .alignment(Alignment::Center)
            .gap(Pixels(16.0))
            .min_width(Pixels(0.0));
            Element::new(cx)
                .height(Pixels(1.0))
                .left(Pixels(18.0))
                .right(Pixels(18.0))
                .width(Stretch(1.0))
                .background_color(Color::rgb(217, 220, 230));

            TabSwitcher::content(cx, move |cx, tab_id, _| {
                VStack::new(cx, |cx| match tab_id {
                    "synth" => {
                        oscillator_panel(cx);
                        HStack::new(cx, |cx| {
                            filter_panel(cx);
                            envelope_panel(cx);
                        })
                        .gap(Pixels(10.0))
                        .min_width(Pixels(0.0));
                    }
                    "effects" => {
                        effects_panel(cx);
                    }
                    "presets" => {
                        crate::ui::preset_browser::preset_browser_panel(cx);
                    }
                    "ai" => {
                        crate::ai::chat_ui::chat_panel(cx);
                    }
                    "audio_copy" => {
                        crate::audio_copy::audio_copy_panel(cx);
                    }
                    _ => {}
                })
                .width(Stretch(1.0))
                .height(Stretch(1.0))
                .min_width(Pixels(0.0))
                .min_height(Pixels(0.0))
                .gap(Pixels(8.0))
                .padding(Pixels(10.0));
            });

            // Inset the keyboard card like the cards above it.
            HStack::new(cx, |cx| {
                HStack::new(cx, |cx| {
                    Label::new(cx, "AUDITION").class("audition-heading");
                    super::keyboard::Keyboard::new(cx, audition_note.clone())
                        .height(Pixels(44.0))
                        .width(Stretch(1.0));
                    Label::new(cx, "C4–C6  click/drag").class("audition-hint");
                })
                .class("audition-panel")
                .height(Pixels(60.0))
                .width(Stretch(1.0))
                .padding_left(Pixels(14.0))
                .padding_right(Pixels(14.0))
                .padding_top(Pixels(10.0))
                .padding_bottom(Pixels(10.0))
                .gap(Pixels(12.0))
                .alignment(Alignment::Center)
                .min_width(Pixels(0.0));
            })
            // Explicit height: an Auto-height wrapper resolved to 0 and vizia
            // then ignored clicks on the keyboard inside it.
            .height(Pixels(70.0))
            .padding_left(Pixels(10.0))
            .padding_right(Pixels(10.0))
            .padding_bottom(Pixels(10.0));

            settings::settings_overlay(cx);
        })
        .class("root");
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tab_switcher::TabSwitcherEvent;
    use vizia_plug::vizia::{backend::BackendContext, events::EventManager};

    #[test]
    fn editor_stylesheets_parse() {
        let mut cx = Context::new();
        for sheet in [
            crate::ui::knob::KNOB_CSS,
            crate::ui::meter::METER_CSS,
            crate::ui::tab_switcher::TABSWITCHER_THEME,
            crate::ai::chat_ui::CHAT_STYLES,
            crate::audio_copy::AUDIO_COPY_STYLES,
            SETTINGS_CSS,
            include_str!("glass.css"),
        ] {
            cx.add_stylesheet(sheet)
                .expect("editor stylesheet is valid CSS");
        }
    }

    #[test]
    fn details_switch_independently_and_expose_filter_amount() {
        let mut backend = BackendContext::new(Context::new());
        let cx = backend.context();
        cx.windows.insert(Entity::root(), Default::default());
        Data {
            params: Default::default(),
            sample_rate: Arc::new(AtomicU32::new(48000_f32.to_bits())),
        }
        .build(cx);
        oscillator_panel(cx);
        let cards = EventContext::new(cx).get_entities_by_class("glass-card");
        assert_eq!(cards.len(), 3);
        filter_panel(cx);
        envelope_panel(cx);
        let count = |backend: &mut BackendContext, class: &str| {
            EventContext::new(backend.context())
                .get_entities_by_class(class)
                .len()
        };
        assert_eq!(count(&mut backend, "slider-row"), 15);
        assert_eq!(count(&mut backend, "knob-stack"), 7);
        let select = |backend: &mut BackendContext, target, tab: &str| {
            backend.send_event(
                Event::new(TabSwitcherEvent::SetActiveTab(tab.to_owned())).target(target),
            );
            EventManager::new().flush_events(backend.context(), |_| {});
        };
        select(&mut backend, cards[1], "unison");
        assert_eq!(count(&mut backend, "slider-row"), 15);
        let cards = EventContext::new(backend.context()).get_entities_by_class("glass-card");
        for card in cards {
            select(&mut backend, card, "filter_env");
        }
        assert_eq!(count(&mut backend, "knob-stack"), 8);
        assert_eq!(count(&mut backend, "slider-row"), 15);
    }

    #[test]
    fn effects_panel_renders_one_card_and_toggle_per_effect() {
        let mut backend = BackendContext::new(Context::new());
        let cx = backend.context();
        cx.windows.insert(Entity::root(), Default::default());
        Data {
            params: Default::default(),
            sample_rate: Arc::new(AtomicU32::new(48000_f32.to_bits())),
        }
        .build(cx);
        effects_panel(cx);
        let count = |backend: &mut BackendContext, class: &str| {
            EventContext::new(backend.context())
                .get_entities_by_class(class)
                .len()
        };
        assert_eq!(count(&mut backend, "fx-card"), 5);
        assert_eq!(count(&mut backend, "fx-toggle"), 5);
        assert_eq!(count(&mut backend, "knob-stack"), 15);
    }
}
