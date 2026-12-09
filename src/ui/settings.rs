//! Global settings: the gear button shown in the app header and the modal
//! overlay it toggles. The overlay is organised as a left-hand tab rail with
//! three sections:
//!
//! - **AI** — pick the provider (OpenRouter, Google AI Studio, or a local Ollama server) and its
//!   model/key. Both the AI Assist chat and the Audio Copy "AI Match" load the
//!   shared [`AiConfig`] from disk on demand, so changes here apply everywhere.
//! - **Color Scheme** — placeholder for future theming.
//! - **About** — version / creator / links.

use vizia_plug::vizia::prelude::*;

use crate::ai::cli_agent::{CliKind, resolve_binary};
use crate::ai::llm::{AiConfig, AiProvider, SUGGESTED_MODELS, SUGGESTED_OLLAMA_MODELS};

pub const SETTINGS_CSS: &str = r#"
    .settings-gear {
        width: 30px;
        height: 30px;
        background-color: #e1dcf4;
        border: 1px solid #b6accf;
        corner-radius: 6px;
        color: #514664;
        font-size: 14px;
        alignment: center;
        transition: border-color 120ms, color 120ms;
    }
    .settings-gear:hover { border-color: #6241b8; color: #261d40; }

    .settings-overlay {
        position-type: absolute;
        width: 100%;
        height: 100%;
        left: 0px;
        top: 0px;
        background-color: #28204766;
        alignment: center;
    }
    .settings-card {
        width: 620px;
        background-color: #f0edfc;
        border: 1px solid #b6accf;
        corner-radius: 10px;
        padding: 16px;
        gap: 12px;
    }
    .settings-titlerow { height: 24px; gap: 8px; alignment: center; }
    .settings-label {
        color: #261d40;
        font-size: 13px;
        font-weight: 700;
        width: 1s;
        height: 24px;
        alignment: left;
    }
    .settings-sublabel {
        color: #514664;
        font-size: 10px;
        font-weight: 600;
        height: 14px;
        alignment: left;
    }
    .settings-hint { color: #594f6d; font-size: 9px; alignment: left; }

    /* ---- Body: fixed rail + scrollable content column ---- */
    .settings-body { height: 420px; gap: 16px; }
    .settings-rail { width: 150px; gap: 4px; }
    .nav-item {
        height: 34px;
        background-color: transparent;
        border: 1px solid transparent;
        corner-radius: 6px;
        color: #514664;
        font-size: 12px;
        font-weight: 600;
        padding-left: 12px;
        alignment: left;
        transition: background-color 120ms, color 120ms;
    }
    .nav-item:hover { background-color: #e1dcf4; color: #261d40; }
    .nav-item.active {
        background-color: #e1dcf4;
        border-color: #6241b8;
        color: #261d40;
    }
    .settings-scroll { width: 1s; height: 1s; }
    .settings-content { width: 1s; height: auto; gap: 8px; padding-right: 8px; }
    .section-title {
        color: #261d40;
        font-size: 13px;
        font-weight: 700;
        height: 18px;
        alignment: left;
    }

    .settings-input {
        background-color: #faf8ff;
        border: 1px solid #b6accf;
        corner-radius: 4px;
        color: #261d40;
        font-size: 11px;
        height: 28px;
        padding-left: 8px;
        width: 1s;
    }
    .settings-input:focus-visible { border-color: #6241b8; }

    /* ---- Provider radio ---- */
    button.radio-row {
        height: 44px;
        gap: 12px;
        alignment: left;
        padding-left: 12px;
        padding-right: 12px;
        background-color: #faf8ff;
        border: 1px solid #b6accf;
        corner-radius: 6px;
        width: 1s;
        transition: border-color 120ms;
    }
    button.radio-row:hover { border-color: #6241b8; background-color: #dcd1f6; }
    button.radio-row.selected { border-color: #6241b8; background-color: #dcd1f6; }
    .radio-dot {
        width: 14px;
        height: 14px;
        corner-radius: 7px;
        border: 2px solid #475569;
        background-color: transparent;
    }
    .radio-dot.on { border-color: #6241b8; background-color: #6241b8; }
    .radio-copy { gap: 2px; alignment: left; }
    .radio-title { color: #261d40; font-size: 11px; font-weight: 700; alignment: left; }
    .radio-sub { color: #594f6d; font-size: 9px; alignment: left; }

    /* ---- Model quick-pick chips ---- */
    .settings-models { gap: 6px; height: 26px; alignment: left; }
    .model-btn {
        height: 22px;
        background-color: #e1dcf4;
        border: 1px solid #b6accf;
        corner-radius: 4px;
        color: #514664;
        font-size: 10px;
        padding-left: 10px;
        padding-right: 10px;
        alignment: center;
    }
    .model-btn:hover { border-color: #6241b8; }
    .model-btn.selected { background-color: #6241b8; color: #ffffff; }

    /* ---- About ---- */
    .about-name { color: #261d40; font-size: 18px; font-weight: 800; }
    .about-tag { color: #6241b8; font-size: 10px; font-weight: 700; }
    .about-row { gap: 8px; alignment: left; height: 16px; }
    .about-key {
        color: #594f6d;
        font-size: 10px;
        font-weight: 700;
        width: 72px;
        height: 16px;
        alignment: left;
    }
    .about-val { color: #362953; font-size: 10px; height: 16px; alignment: left; }
    .about-body { color: #514664; font-size: 10px; line-height: 1.5; }

    .placeholder {
        color: #594f6d;
        font-size: 11px;
        line-height: 1.5;
    }

    .settings-done-row { height: 28px; alignment: right; }
    .settings-done {
        height: 28px;
        background-color: #6241b8;
        corner-radius: 4px;
        color: #ffffff;
        font-size: 11px;
        padding-left: 14px;
        padding-right: 14px;
        alignment: center;
    }
    .settings-done:hover { background-color: #5232a4; }
    .settings-close {
        width: 24px;
        height: 24px;
        background-color: transparent;
        color: #514664;
        font-size: 13px;
        alignment: center;
    }
    .settings-close:hover { color: #261d40; }
"#;

/// Which left-rail section is showing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Data)]
pub enum SettingsSection {
    Ai,
    Colors,
    About,
}

pub enum SettingsEvent {
    /// Toggle the overlay open/closed (the gear button).
    Toggle,
    /// Force the overlay closed (Done / ✕ / backdrop).
    Close,
    SelectSection(SettingsSection),
    SetProvider(AiProvider),
    SetApiKey(String),
    SetModel(String),
    SetGeminiApiKey(String),
    SetGeminiModel(String),
    SetOllamaUrl(String),
    SetOllamaModel(String),
    SetClaudeCliPath(String),
    SetClaudeModel(String),
    SetOpencodeCliPath(String),
    SetOpencodeModel(String),
    SetAntigravityCliPath(String),
    SetAntigravityModel(String),
}

#[derive(Lens)]
pub struct SettingsState {
    pub is_open: bool,
    pub section: SettingsSection,
    pub provider: AiProvider,
    pub api_key: String,
    pub model: String,
    pub gemini_api_key: String,
    pub gemini_model: String,
    pub ollama_url: String,
    pub ollama_model: String,
    pub claude_cli_path: String,
    pub claude_model: String,
    pub opencode_cli_path: String,
    pub opencode_model: String,
    pub antigravity_cli_path: String,
    pub antigravity_model: String,
    /// Held only so a settings write round-trips temperature unchanged.
    temperature: f32,
}

impl SettingsState {
    fn persist(&self) {
        let cfg = AiConfig {
            provider: self.provider,
            api_key: self.api_key.clone(),
            model: self.model.clone(),
            gemini_api_key: self.gemini_api_key.clone(),
            gemini_model: self.gemini_model.clone(),
            ollama_url: self.ollama_url.clone(),
            ollama_model: self.ollama_model.clone(),
            claude_cli_path: self.claude_cli_path.clone(),
            claude_model: self.claude_model.clone(),
            opencode_cli_path: self.opencode_cli_path.clone(),
            opencode_model: self.opencode_model.clone(),
            antigravity_cli_path: self.antigravity_cli_path.clone(),
            antigravity_model: self.antigravity_model.clone(),
            temperature: self.temperature,
        };
        let _ = cfg.save();
    }
}

impl Model for SettingsState {
    fn event(&mut self, _cx: &mut EventContext, event: &mut Event) {
        event.map(|ev: &SettingsEvent, _meta| match ev {
            SettingsEvent::Toggle => self.is_open = !self.is_open,
            SettingsEvent::Close => self.is_open = false,
            SettingsEvent::SelectSection(s) => self.section = *s,
            SettingsEvent::SetProvider(p) => {
                self.provider = *p;
                self.persist();
            }
            SettingsEvent::SetApiKey(k) => {
                // Trim pasted whitespace/newlines so the saved key is usable as-is.
                self.api_key = k.trim().to_string();
                self.persist();
            }
            SettingsEvent::SetModel(m) => {
                self.model = m.trim().to_string();
                self.persist();
            }
            SettingsEvent::SetGeminiApiKey(k) => {
                self.gemini_api_key = k.trim().to_string();
                self.persist();
            }
            SettingsEvent::SetGeminiModel(m) => {
                self.gemini_model = m.trim().to_string();
                self.persist();
            }
            SettingsEvent::SetOllamaUrl(u) => {
                self.ollama_url = u.trim().to_string();
                self.persist();
            }
            SettingsEvent::SetOllamaModel(m) => {
                self.ollama_model = m.trim().to_string();
                self.persist();
            }
            SettingsEvent::SetClaudeCliPath(p) => {
                self.claude_cli_path = p.trim().to_string();
                self.persist();
            }
            SettingsEvent::SetClaudeModel(m) => {
                self.claude_model = m.trim().to_string();
                self.persist();
            }
            SettingsEvent::SetOpencodeCliPath(p) => {
                self.opencode_cli_path = p.trim().to_string();
                self.persist();
            }
            SettingsEvent::SetOpencodeModel(m) => {
                self.opencode_model = m.trim().to_string();
                self.persist();
            }
            SettingsEvent::SetAntigravityCliPath(p) => {
                self.antigravity_cli_path = p.trim().to_string();
                self.persist();
            }
            SettingsEvent::SetAntigravityModel(m) => {
                self.antigravity_model = m.trim().to_string();
                self.persist();
            }
        });
    }
}

/// Build the shared settings model on the current (root) context. Call once,
/// before placing [`settings_button`] / [`settings_overlay`].
pub fn build_settings_model(cx: &mut Context) {
    let cfg = AiConfig::load();
    SettingsState::from_config(cfg).build(cx);
}

impl SettingsState {
    fn from_config(cfg: AiConfig) -> Self {
        Self {
            is_open: false,
            section: SettingsSection::Ai,
            provider: cfg.provider,
            api_key: cfg.api_key,
            model: cfg.model,
            gemini_api_key: cfg.gemini_api_key,
            gemini_model: cfg.gemini_model,
            ollama_url: cfg.ollama_url,
            ollama_model: cfg.ollama_model,
            claude_cli_path: cfg.claude_cli_path,
            claude_model: cfg.claude_model,
            opencode_cli_path: cfg.opencode_cli_path,
            opencode_model: cfg.opencode_model,
            antigravity_cli_path: cfg.antigravity_cli_path,
            antigravity_model: cfg.antigravity_model,
            temperature: cfg.temperature,
        }
    }
}

/// The gear button for the app header.
pub fn settings_button(cx: &mut Context) {
    Button::new(cx, |cx| Label::new(cx, "⚙"))
        .on_press(|cx| cx.emit(SettingsEvent::Toggle))
        .class("settings-gear");
}

/// One left-rail entry.
fn nav_item(cx: &mut Context, label: &str, section: SettingsSection) {
    Button::new(cx, |cx| Label::new(cx, label))
        .on_press(move |cx| cx.emit(SettingsEvent::SelectSection(section)))
        .class("nav-item")
        .width(Stretch(1.0))
        .cursor(CursorIcon::Hand)
        .toggle_class("active", SettingsState::section.map(move |s| *s == section));
}

/// One provider radio option (dot + title + subtitle), whole row clickable.
fn provider_radio(cx: &mut Context, title: &str, sub: &str, value: AiProvider) {
    Button::new(cx, |cx| {
        HStack::new(cx, |cx| {
            Element::new(cx)
                .class("radio-dot")
                .toggle_class("on", SettingsState::provider.map(move |p| *p == value));
            VStack::new(cx, |cx| {
                Label::new(cx, title).class("radio-title");
                Label::new(cx, sub).class("radio-sub");
            })
            .class("radio-copy");
        })
        .width(Stretch(1.0))
        .gap(Pixels(10.0))
        .alignment(Alignment::Left)
    })
    .class("radio-row")
    .cursor(CursorIcon::Hand)
    .toggle_class(
        "selected",
        SettingsState::provider.map(move |p| *p == value),
    )
    .on_press(move |cx| cx.emit(SettingsEvent::SetProvider(value)));
}

/// The AI section: provider radios + provider-specific fields.
fn ai_section(cx: &mut Context) {
    Label::new(cx, "AI PROVIDER").class("section-title");
    VStack::new(cx, |cx| {
        provider_radio(
            cx,
            "OpenRouter",
            "Cloud API · needs a key",
            AiProvider::OpenRouter,
        );
        provider_radio(
            cx,
            "Google AI Studio",
            "Gemini API · Google API key",
            AiProvider::GoogleAiStudio,
        );
        provider_radio(
            cx,
            "Ollama",
            "Local · runs on your machine",
            AiProvider::Ollama,
        );
        provider_radio(
            cx,
            "Claude Code",
            "Uses your claude login",
            AiProvider::ClaudeCode,
        );
        provider_radio(
            cx,
            "OpenCode",
            "Uses your opencode login",
            AiProvider::OpenCode,
        );
        provider_radio(
            cx,
            "Antigravity",
            "Uses your agy login",
            AiProvider::Antigravity,
        );
    })
    .gap(Pixels(8.0))
    .height(Auto);

    Binding::new(cx, SettingsState::provider, |cx, provider| {
        match provider.get(cx) {
            AiProvider::OpenRouter => {
                Label::new(cx, "OpenRouter API Key").class("settings-sublabel");
                Textbox::new(cx, SettingsState::api_key)
                    .class("settings-input")
                    .width(Stretch(1.0))
                    .on_edit(|cx, k| cx.emit(SettingsEvent::SetApiKey(k)));
                Label::new(cx, "Create a key at openrouter.ai/keys").class("settings-hint");

                Label::new(cx, "Model").class("settings-sublabel");
                Textbox::new(cx, SettingsState::model)
                    .class("settings-input")
                    .width(Stretch(1.0))
                    .on_edit(|cx, m| cx.emit(SettingsEvent::SetModel(m)));
                HStack::new(cx, |cx| {
                    for (slug, label) in SUGGESTED_MODELS {
                        let slug = *slug;
                        Button::new(cx, move |cx| Label::new(cx, *label))
                            .on_press(move |cx| cx.emit(SettingsEvent::SetModel(slug.to_string())))
                            .class("model-btn")
                            .toggle_class("selected", SettingsState::model.map(move |s| s == slug));
                    }
                })
                .class("settings-models");
                Label::new(cx, "Any OpenRouter slug, e.g. openai/gpt-4o").class("settings-hint");
            }
            AiProvider::GoogleAiStudio => {
                Label::new(cx, "Google AI Studio API Key").class("settings-sublabel");
                Textbox::new(cx, SettingsState::gemini_api_key)
                    .class("settings-input")
                    .width(Stretch(1.0))
                    .on_edit(|cx, k| cx.emit(SettingsEvent::SetGeminiApiKey(k)));
                Label::new(cx, "Use a Gemini API key from aistudio.google.com/apikey")
                    .class("settings-hint");
                Label::new(cx, "Gemini Model").class("settings-sublabel");
                Textbox::new(cx, SettingsState::gemini_model)
                    .class("settings-input")
                    .width(Stretch(1.0))
                    .on_edit(|cx, m| cx.emit(SettingsEvent::SetGeminiModel(m)));
                Label::new(cx, "Use a Gemini model ID, without the google/ prefix.")
                    .class("settings-hint");
            }
            AiProvider::Ollama => {
                Label::new(cx, "Server URL").class("settings-sublabel");
                Textbox::new(cx, SettingsState::ollama_url)
                    .class("settings-input")
                    .width(Stretch(1.0))
                    .on_edit(|cx, u| cx.emit(SettingsEvent::SetOllamaUrl(u)));
                Label::new(
                    cx,
                    "Default http://localhost:11434 · start it with `ollama serve`",
                )
                .class("settings-hint");

                Label::new(cx, "Model").class("settings-sublabel");
                Textbox::new(cx, SettingsState::ollama_model)
                    .class("settings-input")
                    .width(Stretch(1.0))
                    .on_edit(|cx, m| cx.emit(SettingsEvent::SetOllamaModel(m)));
                HStack::new(cx, |cx| {
                    for (slug, label) in SUGGESTED_OLLAMA_MODELS {
                        let slug = *slug;
                        Button::new(cx, move |cx| Label::new(cx, *label))
                            .on_press(move |cx| {
                                cx.emit(SettingsEvent::SetOllamaModel(slug.to_string()))
                            })
                            .class("model-btn")
                            .toggle_class(
                                "selected",
                                SettingsState::ollama_model.map(move |s| s == slug),
                            );
                    }
                })
                .class("settings-models");
                Label::new(
                    cx,
                    "Pull it first (`ollama pull llama3.1`). Use a tool-calling model.",
                )
                .class("settings-hint");
            }
            AiProvider::ClaudeCode => {
                cli_path_field(
                    cx,
                    SettingsState::claude_cli_path,
                    SettingsEvent::SetClaudeCliPath,
                    CliKind::ClaudeCode,
                );
                cli_model_field(
                    cx,
                    SettingsState::claude_model,
                    SettingsEvent::SetClaudeModel,
                    "Optional · empty uses the CLI default",
                );
            }
            AiProvider::OpenCode => {
                cli_path_field(
                    cx,
                    SettingsState::opencode_cli_path,
                    SettingsEvent::SetOpencodeCliPath,
                    CliKind::OpenCode,
                );
                cli_model_field(
                    cx,
                    SettingsState::opencode_model,
                    SettingsEvent::SetOpencodeModel,
                    "Provider/model slug · default opencode-go/subq-savant-1.4-free",
                );
            }
            AiProvider::Antigravity => {
                cli_path_field(
                    cx,
                    SettingsState::antigravity_cli_path,
                    SettingsEvent::SetAntigravityCliPath,
                    CliKind::Antigravity,
                );
                cli_model_field(
                    cx,
                    SettingsState::antigravity_model,
                    SettingsEvent::SetAntigravityModel,
                    "Optional · empty uses the CLI default",
                );
            }
        }
    });
}

/// CLI binary override input plus a hint showing where it resolves by default.
fn cli_path_field(
    cx: &mut Context,
    path: impl Lens<Target = String> + 'static,
    on_path: fn(String) -> SettingsEvent,
    kind: CliKind,
) {
    Label::new(cx, "CLI Path").class("settings-sublabel");
    Textbox::new(cx, path)
        .class("settings-input")
        .width(Stretch(1.0))
        .on_edit(move |cx, value| cx.emit(on_path(value)));
    let hint = cli_hint(kind);
    Label::new(cx, hint.as_str()).class("settings-hint");
}

/// Model input for a CLI provider (`hint` explains the default).
fn cli_model_field(
    cx: &mut Context,
    model: impl Lens<Target = String> + 'static,
    on_model: fn(String) -> SettingsEvent,
    hint: &str,
) {
    Label::new(cx, "Model").class("settings-sublabel");
    Textbox::new(cx, model)
        .class("settings-input")
        .width(Stretch(1.0))
        .on_edit(move |cx, value| cx.emit(on_model(value)));
    Label::new(cx, hint).class("settings-hint");
}

/// Hint for an empty CLI path: where the binary currently resolves.
fn cli_hint(kind: CliKind) -> String {
    match resolve_binary(kind, "") {
        Some(path) => format!(
            "Empty resolves `{}` · {}",
            kind.binary_name(),
            path.display()
        ),
        None => format!(
            "Empty searches PATH for `{}` (not found right now)",
            kind.binary_name()
        ),
    }
}

/// The About section.
fn about_section(cx: &mut Context) {
    Label::new(cx, "TONEMORPH").class("about-name");
    Label::new(cx, "POLYPHONIC TRIPLE-OSCILLATOR SYNTH").class("about-tag");

    VStack::new(cx, |cx| {
        about_row(cx, "Version", env!("CARGO_PKG_VERSION"));
        about_row(cx, "Creator", "Nikhil Sharma");
        about_row(cx, "Engine", "Nice-plug · vizia · Rust 2024");
        about_row(cx, "Formats", "CLAP · VST3 · Standalone");
    })
    .gap(Pixels(6.0))
    .top(Pixels(6.0));

    Label::new(
        cx,
        "A subtractive synth with three oscillators, a multimode filter, dual ADSR \
         envelopes, and an AI sound-design assistant. Built on Nice-plug with a vizia GUI.",
    )
    .class("about-body")
    .width(Stretch(1.0))
    .top(Pixels(8.0));
}

fn about_row(cx: &mut Context, key: &str, val: &str) {
    HStack::new(cx, |cx| {
        Label::new(cx, key).class("about-key");
        Label::new(cx, val).class("about-val");
    })
    .class("about-row");
}

/// The Color Scheme section — placeholder until theming lands.
fn colors_section(cx: &mut Context) {
    Label::new(cx, "COLOR SCHEME").class("section-title");
    Label::new(
        cx,
        "Theme customization is coming soon. You'll be able to pick an accent \
         color and light/dark surfaces here.",
    )
    .class("placeholder")
    .width(Stretch(1.0));
}

/// The modal settings overlay. Renders nothing while closed; place it last in
/// the root so it floats above the tabs when open.
pub fn settings_overlay(cx: &mut Context) {
    Binding::new(cx, SettingsState::is_open, |cx, open| {
        if !open.get(cx) {
            return;
        }
        // Full-window backdrop; clicking it (outside the card) closes settings.
        VStack::new(cx, |cx| {
            VStack::new(cx, |cx| {
                HStack::new(cx, |cx| {
                    Label::new(cx, "SETTINGS").class("settings-label");
                    Button::new(cx, |cx| Label::new(cx, "✕"))
                        .on_press(|cx| cx.emit(SettingsEvent::Close))
                        .class("settings-close");
                })
                .class("settings-titlerow");

                HStack::new(cx, |cx| {
                    VStack::new(cx, |cx| {
                        nav_item(cx, "AI", SettingsSection::Ai);
                        nav_item(cx, "Color Scheme", SettingsSection::Colors);
                        nav_item(cx, "About", SettingsSection::About);
                    })
                    .class("settings-rail");

                    ScrollView::new(cx, |cx| {
                        VStack::new(cx, |cx| {
                            Binding::new(cx, SettingsState::section, |cx, section| {
                                match section.get(cx) {
                                    SettingsSection::Ai => ai_section(cx),
                                    SettingsSection::Colors => colors_section(cx),
                                    SettingsSection::About => about_section(cx),
                                }
                            });
                        })
                        .class("settings-content");
                    })
                    .class("settings-scroll")
                    .show_horizontal_scrollbar(false);
                })
                .class("settings-body");

                HStack::new(cx, |cx| {
                    Button::new(cx, |cx| Label::new(cx, "Done"))
                        .on_press(|cx| cx.emit(SettingsEvent::Close))
                        .class("settings-done");
                })
                .class("settings-done-row");
            })
            .class("settings-card")
            // Swallow clicks on the card so they don't reach the backdrop.
            .on_press(|_| {});
        })
        .class("settings-overlay")
        .on_press(|cx| cx.emit(SettingsEvent::Close));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_overlay_opens_switches_sections_and_closes() {
        let mut state = SettingsState::from_config(AiConfig::default());
        let mut context = Context::new();
        let mut cx = EventContext::new(&mut context);
        state.event(&mut cx, &mut Event::new(SettingsEvent::Toggle));
        assert!(state.is_open);
        state.event(
            &mut cx,
            &mut Event::new(SettingsEvent::SelectSection(SettingsSection::About)),
        );
        assert_eq!(state.section, SettingsSection::About);
        state.event(&mut cx, &mut Event::new(SettingsEvent::Close));
        assert!(!state.is_open);
        assert_eq!(state.temperature, 0.7);
    }
}

#[cfg(test)]
#[path = "settings_overlay_tests.rs"]
mod overlay_tests;
