//! The "AI ASSIST" tab: a chat panel that drives the synth via the OpenRouter
//! tool-calling loop in [`super::llm`]. Identified, validated worker commands
//! return to the stable editor model before it emits host parameter gestures.
//!
//! The API key / model live in the global settings overlay (the header gear);
//! this panel loads the shared [`super::llm::AiConfig`] from disk each time it sends.

use crate::SineParams;
use crate::jobs::{EditorServices, JobOwner, JobTicket};
use std::sync::Arc;
use vizia_plug::vizia::prelude::*;

// This `vizia_style` revision silently drops legacy spacing names like
// `row-between`/`col-between`/`border-radius` (see editor.rs). Use `gap` for
// stack spacing and `corner-radius` for rounded corners, or layout collapses.
pub const CHAT_STYLES: &str = r#"
    .chat-root {
        width: 1s;
        height: 1s;
        min-width: 0px;
        min-height: 0px;
        padding: 12px;
        gap: 8px;
        background-color: #eeeafa;
    }
    .chat-header {
        height: 30px;
        gap: 8px;
        alignment: center;
        min-width: 0px;
    }
    .chat-title {
        color: #261d40;
        font-size: 12px;
        font-weight: 700;
        width: 1s;
        min-width: 0px;
        alignment: left;
    }
    .chat-iconbtn {
        height: 26px;
        background-color: #e1dcf4;
        border: 1px solid #b6accf;
        corner-radius: 6px;
        color: #514664;
        font-size: 10px;
        padding-left: 10px;
        padding-right: 10px;
        alignment: center;
    }
    .chat-iconbtn:hover { border-color: #6241b8; color: #261d40; }
    .chat-actions-trigger {
        min-width: 72px;
    }
    .chat-actions-menu {
        width: 220px;
        min-width: 220px;
        background-color: #f7f4ff;
        border: 1px solid #b6accf;
        corner-radius: 8px;
        padding: 6px;
        gap: 4px;
    }
    .chat-menu-section {
        color: #7a6d90;
        font-size: 9px;
        font-weight: 700;
        padding-left: 6px;
        padding-top: 2px;
    }
    .chat-menu-item {
        width: 1s;
        height: 26px;
        background-color: transparent;
        corner-radius: 4px;
        color: #3d3357;
        font-size: 10px;
        padding-left: 8px;
        padding-right: 8px;
        alignment: left;
    }
    .chat-menu-item:hover { background-color: #e8e2f8; color: #261d40; }
    .chat-menu-sep {
        width: 1s;
        height: 1px;
        background-color: #ddd6ef;
        margin-top: 2px;
        margin-bottom: 2px;
    }
    .chat-locks {
        color: #7a3d52;
        font-size: 9px;
        line-height: 1.3;
        width: 1s;
        min-width: 0px;
        padding: 4px 6px;
        background-color: #f6eff5;
        corner-radius: 4px;
        text-wrap: wrap;
    }
    .chat-transcript {
        width: 1s;
        height: 1s;
        min-width: 0px;
        min-height: 0px;
        background-color: #faf8ff;
        border: 1px solid #cfc6e4;
        corner-radius: 10px;
        padding: 10px;
    }
    .msg-list {
        width: 1s;
        min-width: 0px;
        gap: 10px;
    }
    .msg-row {
        width: 1s;
        min-width: 0px;
    }
    .msg-row-user { alignment: right; }
    .msg-row-ai { alignment: left; }
    .msg-row-tool { alignment: left; }
    .bubble {
        max-width: 75%;
        min-width: 0px;
        gap: 4px;
        padding: 9px 12px;
    }
    .bubble-user {
        background-color: #6241b8;
        border: 1px solid #5a3aa8;
        corner-radius: 14px;
        corner-bottom-right-radius: 4px;
    }
    .bubble-ai {
        background-color: #f0ecfb;
        border: 1px solid #ddd6ef;
        corner-radius: 14px;
        corner-bottom-left-radius: 4px;
    }
    .msg-role {
        font-size: 9px;
        font-weight: 700;
        text-transform: uppercase;
    }
    .msg-role-user { color: #e6ddff; alignment: right; }
    .msg-role-ai { color: #6241b8; }
    .msg-text {
        font-size: 11px;
        line-height: 1.45;
        width: 1s;
        min-width: 0px;
        text-wrap: wrap;
    }
    .msg-text-user { color: #ffffff; }
    .msg-text-ai { color: #261d40; }
    .tool-card {
        max-width: 82%;
        min-width: 0px;
        gap: 2px;
        padding: 6px 10px;
        background-color: #f4f1fa;
        border: 1px solid #e3ddf0;
        corner-radius: 8px;
        margin-left: 6px;
    }
    .tool-role {
        font-size: 8px;
        font-weight: 700;
        color: #7a6d90;
        text-transform: uppercase;
    }
    .tool-text {
        color: #5a506e;
        font-size: 10px;
        line-height: 1.35;
        width: 1s;
        min-width: 0px;
        text-wrap: wrap;
    }
    .empty-state {
        width: 1s;
        height: 1s;
        min-width: 0px;
        min-height: 0px;
        alignment: center;
        gap: 10px;
        padding: 24px;
    }
    .empty-title {
        color: #261d40;
        font-size: 15px;
        font-weight: 700;
        alignment: center;
    }
    .empty-text {
        color: #5a506e;
        font-size: 11px;
        line-height: 1.5;
        max-width: 420px;
        min-width: 0px;
        alignment: center;
        text-wrap: wrap;
    }
    .empty-chips {
        width: 1s;
        min-width: 0px;
        gap: 8px;
        alignment: center;
        padding-top: 6px;
    }
    .chat-status {
        color: #514664;
        font-size: 10px;
        min-height: 14px;
        width: 1s;
        min-width: 0px;
        alignment: left;
        text-wrap: wrap;
    }
    .chip-row {
        width: 1s;
        min-width: 0px;
        gap: 6px;
        alignment: left;
    }
    .chip-scroll {
        width: 1s;
        min-width: 0px;
        height: 30px;
    }
    .prompt-chip {
        height: 24px;
        background-color: #e8e2f8;
        border: 1px solid #b6accf;
        corner-radius: 12px;
        color: #514664;
        font-size: 10px;
        padding-left: 10px;
        padding-right: 10px;
        alignment: center;
    }
    .prompt-chip:hover { border-color: #6241b8; color: #261d40; }
    .chat-inputrow {
        min-height: 38px;
        gap: 8px;
        width: 1s;
        min-width: 0px;
        alignment: center;
    }
    .chat-input {
        background-color: #faf8ff;
        border: 1px solid #b6accf;
        corner-radius: 19px;
        color: #261d40;
        font-size: 11px;
        height: 38px;
        min-width: 0px;
        padding-left: 14px;
        padding-right: 14px;
    }
    .chat-input:focus-visible { border-color: #6241b8; }
    .chat-send {
        height: 36px;
        min-width: 64px;
        background-color: #6241b8;
        corner-radius: 18px;
        color: #ffffff;
        font-size: 11px;
        padding-left: 16px;
        padding-right: 16px;
        alignment: center;
    }
    .chat-send:hover { background-color: #5232a4; }
    .chat-stop {
        height: 36px;
        min-width: 64px;
        background-color: #f9d9df;
        border: 1px solid #F43F5E;
        corner-radius: 18px;
        color: #702639;
        font-size: 11px;
        padding-left: 16px;
        padding-right: 16px;
        alignment: center;
    }
    .chat-stop:hover { background-color: #F43F5E; color: #eeeafa; }
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Data)]
pub enum Role {
    User,
    Assistant,
    Tool,
}

#[derive(Clone, Data)]
pub struct ChatMessage {
    pub role: Role,
    pub text: String,
}

/// The opening assistant message, shown on launch and after "Clear".
fn greeting() -> ChatMessage {
    ChatMessage {
        role: Role::Assistant,
        text: "Describe a sound and I'll dial it in — e.g. \"warm detuned pad\" — \
               or ask me to save/load a preset. Choose your AI provider and set its API key in the \
               settings gear (⚙, top-right) first."
            .to_string(),
    }
}

pub enum ChatEvent {
    EditInput(String),
    Send,
    Receive(JobTicket, String),
    ToolLog(JobTicket, String),
    Command(Arc<super::tools::CommandRequest>),
    Stop,
    Clear,
    PromptChip(String),
    Undo,
    SnapshotA,
    SnapshotB,
    RestoreA,
    RestoreB,
    LockChanged,
    UnlockAll,
    LockInput,
}

#[derive(Lens)]
pub struct ChatState {
    messages: Vec<ChatMessage>,
    input: String,
    sending: bool,
    status: String,
    params: Arc<SineParams>,
    services: Arc<EditorServices>,
    jobs: JobOwner,
    locked: Vec<String>,
    last_changed: Vec<String>,
    undo_snapshot: Option<super::preset::PresetData>,
    snapshot_a: Option<super::preset::PresetData>,
    snapshot_b: Option<super::preset::PresetData>,
    lock_status: String,
}

impl Model for ChatState {
    fn event(&mut self, cx: &mut EventContext, event: &mut Event) {
        event.map(|ev: &ChatEvent, _meta| match ev {
            ChatEvent::EditInput(s) => self.input = s.clone(),
            ChatEvent::Stop => self.on_stop(),
            ChatEvent::Clear => self.on_clear(),
            ChatEvent::Command(request) => self.on_command(cx, request),
            ChatEvent::Receive(ticket, text) => self.on_receive(ticket, text),
            ChatEvent::ToolLog(ticket, text) => self.on_tool_log(ticket, text),
            ChatEvent::Send => self.on_send(cx),
            ChatEvent::PromptChip(prompt) => self.on_prompt_chip(cx, prompt.clone()),
            ChatEvent::Undo => self.on_undo(cx),
            ChatEvent::SnapshotA => self.on_snapshot_a(),
            ChatEvent::SnapshotB => self.on_snapshot_b(),
            ChatEvent::RestoreA => self.on_restore(cx, true),
            ChatEvent::RestoreB => self.on_restore(cx, false),
            ChatEvent::LockChanged => self.on_lock_changed(),
            ChatEvent::UnlockAll => self.on_unlock_all(),
            ChatEvent::LockInput => self.on_lock_input(),
        });
    }
}

impl ChatState {
    pub fn new(params: Arc<SineParams>, services: Arc<EditorServices>) -> Self {
        Self {
            messages: vec![greeting()],
            input: String::new(),
            sending: false,
            status: String::new(),
            params,
            services,
            jobs: JobOwner::default(),
            locked: Vec::new(),
            last_changed: Vec::new(),
            undo_snapshot: None,
            snapshot_a: None,
            snapshot_b: None,
            lock_status: "Locks: none".to_string(),
        }
    }

    fn push_message(&mut self, role: Role, text: impl Into<String>) {
        self.messages.push(ChatMessage {
            role,
            text: text.into(),
        });
    }

    fn refresh_lock_status(&mut self) {
        if self.locked.is_empty() {
            self.lock_status = "Locks: none".to_string();
        } else {
            self.lock_status = format!("Locks ({}): {}", self.locked.len(), self.locked.join(", "));
        }
    }

    fn capture_snapshot(&self) -> super::preset::PresetData {
        super::preset::PresetData::capture(&self.params)
    }

    fn apply_snapshot(
        &self,
        cx: &mut EventContext,
        snapshot: &super::preset::PresetData,
    ) -> Result<(), String> {
        let writes = snapshot.writes(&self.params)?;
        for write in writes {
            write.emit(&self.params, &mut |event| cx.emit(event))?;
        }
        Ok(())
    }

    fn on_stop(&mut self) {
        self.jobs.cancel();
        self.sending = false;
        self.status.clear();
        self.push_message(Role::Tool, "⏹ Stopped.");
    }

    fn on_clear(&mut self) {
        self.jobs.cancel();
        self.sending = false;
        self.status.clear();
        self.last_changed.clear();
        self.messages = vec![greeting()];
    }

    fn on_command(&mut self, cx: &mut EventContext, request: &super::tools::CommandRequest) {
        if self.jobs.accepts(&request.ticket) {
            request.handle_ui(cx, &self.params);
        } else {
            request.reject();
        }
    }

    fn on_receive(&mut self, ticket: &JobTicket, text: &str) {
        if !self.jobs.finish(ticket) {
            return;
        }
        self.sending = false;
        self.status.clear();
        self.push_message(Role::Assistant, text);
    }

    fn on_tool_log(&mut self, ticket: &JobTicket, text: &str) {
        if self.jobs.accepts(ticket) {
            // Track changed parameter names from diff logs ("🎛 name: ...") and preset load lines ("  • name: ...").
            let candidate = text
                .strip_prefix("🎛 ")
                .or_else(|| text.strip_prefix("  • "))
                .unwrap_or("");
            if let Some((name, _)) = candidate.split_once(':') {
                let name = name.trim().to_string();
                if !name.is_empty()
                    && !self.last_changed.contains(&name)
                    && crate::parameter_access::ParameterId::from_name(&name).is_some()
                {
                    self.last_changed.push(name);
                }
            }
            self.push_message(Role::Tool, text);
        }
    }

    fn on_prompt_chip(&mut self, cx: &mut EventContext, prompt: String) {
        if self.sending {
            return;
        }
        self.input = prompt;
        self.on_send(cx);
    }

    fn on_undo(&mut self, cx: &mut EventContext) {
        let Some(snapshot) = self.undo_snapshot.clone() else {
            self.push_message(Role::Tool, "No AI edit to undo.");
            return;
        };
        // Save current as redo-like target by swapping into undo slot.
        let current = self.capture_snapshot();
        match self.apply_snapshot(cx, &snapshot) {
            Ok(()) => {
                self.undo_snapshot = Some(current);
                self.push_message(Role::Tool, "↩ Restored previous snapshot (undo/toggle).");
            }
            Err(e) => self.push_message(Role::Tool, format!("Undo failed: {e}")),
        }
    }

    fn on_snapshot_a(&mut self) {
        self.snapshot_a = Some(self.capture_snapshot());
        self.push_message(Role::Tool, "📌 Snapshot A saved.");
    }

    fn on_snapshot_b(&mut self) {
        self.snapshot_b = Some(self.capture_snapshot());
        self.push_message(Role::Tool, "📌 Snapshot B saved.");
    }

    fn on_restore(&mut self, cx: &mut EventContext, a: bool) {
        let (label, snap) = if a {
            ("A", self.snapshot_a.clone())
        } else {
            ("B", self.snapshot_b.clone())
        };
        let Some(snapshot) = snap else {
            self.push_message(Role::Tool, format!("Snapshot {label} is empty."));
            return;
        };
        // Keep undo snapshot so restore is reversible.
        self.undo_snapshot = Some(self.capture_snapshot());
        match self.apply_snapshot(cx, &snapshot) {
            Ok(()) => self.push_message(Role::Tool, format!("🔁 Restored snapshot {label}.")),
            Err(e) => self.push_message(Role::Tool, format!("Restore {label} failed: {e}")),
        }
    }

    fn on_lock_changed(&mut self) {
        if self.last_changed.is_empty() {
            self.push_message(Role::Tool, "No recent AI-changed parameters to lock.");
            return;
        }
        let mut added = 0usize;
        for name in self.last_changed.clone() {
            if !self.locked.contains(&name) {
                self.locked.push(name);
                added += 1;
            }
        }
        self.refresh_lock_status();
        self.push_message(
            Role::Tool,
            format!("🔒 Locked {added} parameter(s) from last AI edit."),
        );
    }

    fn on_unlock_all(&mut self) {
        self.locked.clear();
        self.refresh_lock_status();
        self.push_message(Role::Tool, "🔓 Cleared all parameter locks.");
    }

    fn on_lock_input(&mut self) {
        let name = self.input.trim().to_string();
        if name.is_empty() {
            self.push_message(
                Role::Tool,
                "Type a parameter name (e.g. filter_cutoff) then press Lock.",
            );
            return;
        }
        if crate::parameter_access::ParameterId::from_name(&name).is_none() {
            self.push_message(Role::Tool, format!("Unknown parameter '{name}'."));
            return;
        }
        if !self.locked.contains(&name) {
            self.locked.push(name.clone());
        }
        self.input.clear();
        self.refresh_lock_status();
        self.push_message(Role::Tool, format!("🔒 Locked {name}."));
    }

    fn on_send(&mut self, cx: &mut EventContext) {
        let text = self.input.trim().to_string();
        if text.is_empty() || self.sending {
            return;
        }
        let cfg = (self.services.load_config)();
        if let Some(err) = cfg.readiness_error() {
            self.push_message(Role::Assistant, err);
            return;
        }
        let Some(rt) = self.services.runtime.clone() else {
            self.status = "Async runtime unavailable.".into();
            return;
        };
        let Some(permit) = self.services.network_workers.try_acquire() else {
            self.status = "AI workers are busy. Try again after a request finishes.".into();
            return;
        };
        self.undo_snapshot = Some(self.capture_snapshot());
        self.last_changed.clear();
        self.input.clear();
        self.push_message(Role::User, text);
        self.sending = true;
        self.status = "Thinking…".into();
        let ticket = self.jobs.start(None);
        let params = self.params.clone();
        let services = self.services.clone();
        let locked = self.locked.clone();
        let convo = self
            .messages
            .iter()
            .map(|m| (m.role, m.text.clone()))
            .collect();
        cx.spawn(move |proxy| {
            let _permit = permit;
            rt.block_on(super::llm::run_conversation(
                super::llm::ConversationContext {
                    proxy,
                    params: &params,
                    cfg: &cfg,
                    ticket,
                    client: &services.client,
                    locked,
                },
                convo,
            ));
        });
    }
}

const PROMPT_CHIPS: [(&str, &str); 5] = [
    (
        "Warmer",
        "Make the sound warmer and softer without changing the overall level too much.",
    ),
    ("Brighter", "Make the sound brighter and more present."),
    ("Wider", "Make the sound wider and more spacious."),
    ("More punch", "Make the sound more punchy and percussive."),
    ("Darker pad", "Turn this into a darker, slower pad."),
];

fn prompt_chips_row(cx: &mut Context) {
    ScrollView::new(cx, |cx| {
        HStack::new(cx, |cx| {
            for (label, prompt) in PROMPT_CHIPS {
                let prompt = prompt.to_string();
                Button::new(cx, move |cx| Label::new(cx, label))
                    .on_press(move |cx| cx.emit(ChatEvent::PromptChip(prompt.clone())))
                    .class("prompt-chip");
            }
        })
        .class("chip-row")
        .height(Pixels(28.0))
        .width(Auto)
        .min_width(Pixels(0.0));
    })
    .class("chip-scroll")
    .height(Pixels(30.0))
    .width(Stretch(1.0))
    .min_width(Pixels(0.0));
}

fn actions_menu(cx: &mut Context) {
    Dropdown::new(
        cx,
        |cx| {
            Button::new(cx, |cx| Label::new(cx, "Edits ▾"))
                .class("chat-iconbtn")
                .class("chat-actions-trigger")
                .on_press(|cx| cx.emit(PopupEvent::Switch));
        },
        |cx| {
            VStack::new(cx, |cx| {
                Label::new(cx, "Edits").class("chat-menu-section");
                menu_item(cx, "Undo last AI edit", || ChatEvent::Undo);
                menu_item(cx, "Save snapshot A", || ChatEvent::SnapshotA);
                menu_item(cx, "Save snapshot B", || ChatEvent::SnapshotB);
                menu_item(cx, "Restore snapshot A", || ChatEvent::RestoreA);
                menu_item(cx, "Restore snapshot B", || ChatEvent::RestoreB);
                Element::new(cx).class("chat-menu-sep");
                Label::new(cx, "Parameter locks").class("chat-menu-section");
                menu_item(cx, "Lock changed parameters", || ChatEvent::LockChanged);
                menu_item(cx, "Lock name from input", || ChatEvent::LockInput);
                menu_item(cx, "Unlock all", || ChatEvent::UnlockAll);
                Element::new(cx).class("chat-menu-sep");
                Label::new(cx, ChatState::lock_status)
                    .class("chat-locks")
                    .width(Stretch(1.0));
            })
            .class("chat-actions-menu")
            .height(Auto);
        },
    )
    .show_arrow(false)
    .placement(Placement::Bottom);
}

fn menu_item<F>(cx: &mut Context, label: &'static str, make: F)
where
    F: Fn() -> ChatEvent + Copy + Send + Sync + 'static,
{
    Button::new(cx, move |cx| Label::new(cx, label))
        .class("chat-menu-item")
        .on_press(move |cx| {
            cx.emit(make());
            cx.emit(PopupEvent::Close);
        });
}

fn chat_transcript(cx: &mut Context) -> Entity {
    ScrollView::new(cx, |cx| {
        Binding::new(
            cx,
            ChatState::messages.map(|m| m.len()),
            move |cx, len_lens| {
                let len = len_lens.get(cx);
                if len <= 1 {
                    VStack::new(cx, |cx| {
                        Label::new(cx, "AI Synth Agent").class("empty-title");
                        Label::new(
                            cx,
                            "Describe a sound and I’ll dial it in. Try a suggestion or type your own request below.",
                        )
                        .class("empty-text");
                        HStack::new(cx, |cx| {
                            for (label, prompt) in PROMPT_CHIPS {
                                let prompt = prompt.to_string();
                                Button::new(cx, move |cx| Label::new(cx, label))
                                    .on_press(move |cx| {
                                        cx.emit(ChatEvent::PromptChip(prompt.clone()))
                                    })
                                    .class("prompt-chip");
                            }
                        })
                        .class("empty-chips")
                        .height(Auto)
                        .width(Stretch(1.0));
                    })
                    .class("empty-state");
                } else {
                    List::new(cx, ChatState::messages, |cx, _, item| {
                        let msg = item.get(cx);
                        match msg.role {
                            Role::Tool => {
                                HStack::new(cx, |cx| {
                                    VStack::new(cx, |cx| {
                                        Label::new(cx, "change").class("tool-role");
                                        Label::new(cx, item.map(|m| m.text.clone()))
                                            .class("tool-text")
                                            .width(Stretch(1.0))
                                            .min_width(Pixels(0.0));
                                    })
                                    .class("tool-card")
                                    .width(Auto)
                                    .max_width(Percentage(82.0));
                                })
                                .class("msg-row")
                                .class("msg-row-tool");
                            }
                            Role::User => {
                                HStack::new(cx, |cx| {
                                    VStack::new(cx, |cx| {
                                        Label::new(cx, "You").class("msg-role").class("msg-role-user");
                                        Label::new(cx, item.map(|m| m.text.clone()))
                                            .class("msg-text")
                                            .class("msg-text-user")
                                            .width(Stretch(1.0))
                                            .min_width(Pixels(0.0));
                                    })
                                    .class("bubble")
                                    .class("bubble-user")
                                    .width(Auto)
                                    .max_width(Percentage(75.0));
                                })
                                .class("msg-row")
                                .class("msg-row-user");
                            }
                            Role::Assistant => {
                                HStack::new(cx, |cx| {
                                    VStack::new(cx, |cx| {
                                        Label::new(cx, "AI").class("msg-role").class("msg-role-ai");
                                        Label::new(cx, item.map(|m| m.text.clone()))
                                            .class("msg-text")
                                            .class("msg-text-ai")
                                            .width(Stretch(1.0))
                                            .min_width(Pixels(0.0));
                                    })
                                    .class("bubble")
                                    .class("bubble-ai")
                                    .width(Auto)
                                    .max_width(Percentage(75.0));
                                })
                                .class("msg-row")
                                .class("msg-row-ai");
                            }
                        }
                    })
                    .class("msg-list")
                    .width(Stretch(1.0))
                    .min_width(Pixels(0.0));
                }
            },
        );
    })
    .class("chat-transcript")
    .width(Stretch(1.0))
    .height(Stretch(1.0))
    .min_width(Pixels(0.0))
    .min_height(Pixels(0.0))
    .entity()
}

/// Disposable view binding the model installed at editor scope.
pub fn chat_panel(cx: &mut Context) {
    VStack::new(cx, |cx| {
        HStack::new(cx, |cx| {
            Label::new(cx, "AI SYNTH AGENT").class("chat-title");
            actions_menu(cx);
            Button::new(cx, |cx| Label::new(cx, "Clear"))
                .on_press(|cx| cx.emit(ChatEvent::Clear))
                .class("chat-iconbtn")
                .width(Pixels(52.0));
        })
        .class("chat-header");

        let transcript = chat_transcript(cx);

        // Auto-scroll the transcript to the newest message. Each `Send`,
        // `ToolLog`, and `Receive` pushes onto `messages`, so binding to its
        // length pins the view to the bottom as the agent streams tool logs and
        // its final reply. `SetY(1.0)` is normalized progress, so it lands at the
        // bottom regardless of the (post-layout) content height.
        Binding::new(cx, ChatState::messages.map(|m| m.len()), move |cx, _len| {
            cx.emit_to(transcript, ScrollEvent::SetY(1.0));
        });

        prompt_chips_row(cx);

        Label::new(cx, ChatState::status)
            .class("chat-status")
            .width(Stretch(1.0));

        HStack::new(cx, |cx| {
            Textbox::new(cx, ChatState::input)
                .class("chat-input")
                .width(Stretch(1.0))
                .min_width(Pixels(0.0))
                .on_edit(|cx, text| cx.emit(ChatEvent::EditInput(text)))
                .on_submit(|cx, _, _| cx.emit(ChatEvent::Send));
            Binding::new(cx, ChatState::sending, |cx, sending| {
                if sending.get(cx) {
                    Button::new(cx, |cx| Label::new(cx, "Stop"))
                        .on_press(|cx| cx.emit(ChatEvent::Stop))
                        .class("chat-stop");
                } else {
                    Button::new(cx, |cx| Label::new(cx, "Send"))
                        .on_press(|cx| cx.emit(ChatEvent::Send))
                        .class("chat-send");
                }
            });
        })
        .class("chat-inputrow");
    })
    .class("chat-root")
    .width(Stretch(1.0))
    .height(Stretch(1.0))
    .min_width(Pixels(0.0))
    .min_height(Pixels(0.0));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> ChatState {
        ChatState::new(
            Arc::new(SineParams::default()),
            Arc::new(EditorServices::default()),
        )
    }
    fn change(state: &mut ChatState, event: ChatEvent) {
        let mut context = Context::new();
        state.event(&mut EventContext::new(&mut context), &mut Event::new(event));
    }
    #[test]
    fn blank_or_duplicate_send_is_ignored_without_loading_settings() {
        let mut state = state();
        change(&mut state, ChatEvent::EditInput("   ".into()));
        change(&mut state, ChatEvent::Send);
        assert_eq!(state.messages.len(), 1);
        state.sending = true;
        change(&mut state, ChatEvent::EditInput("hello".into()));
        change(&mut state, ChatEvent::Send);
        assert_eq!(state.input, "hello");
    }
    #[test]
    fn stop_restart_rejects_old_logs_and_reply_without_clearing_new_busy_state() {
        let mut state = state();
        let old = state.jobs.start(None);
        change(&mut state, ChatEvent::Stop);
        let current = state.jobs.start(None);
        state.sending = true;
        state.status = "Thinking".into();
        let count = state.messages.len();
        change(&mut state, ChatEvent::ToolLog(old.clone(), "stale".into()));
        change(&mut state, ChatEvent::Receive(old, "stale failure".into()));
        assert_eq!(state.messages.len(), count);
        assert!(state.sending);
        assert_eq!(state.status, "Thinking");
        change(
            &mut state,
            ChatEvent::ToolLog(current.clone(), "applied".into()),
        );
        change(&mut state, ChatEvent::Receive(current, "done".into()));
        assert!(!state.sending);
        assert_eq!(state.messages.last().unwrap().text, "done");
    }
    #[test]
    fn clear_restart_and_close_invalidate_old_work() {
        let mut state = state();
        let old = state.jobs.start(None);
        change(&mut state, ChatEvent::Clear);
        let current = state.jobs.start(None);
        change(&mut state, ChatEvent::Receive(old, "stale".into()));
        assert_eq!(state.messages.len(), 1);
        drop(state);
        assert!(!current.is_current());
    }
    #[test]
    fn rebuilding_tab_views_preserves_transcript_input_and_job_until_editor_close() {
        let mut context = Context::new();
        let mut state = state();
        state.input = "keep this draft".into();
        state.messages.push(ChatMessage {
            role: Role::User,
            text: "kept message".into(),
        });
        let ticket = state.jobs.start(None);
        state.sending = true;
        state.build(&mut context);
        // Vizia's backend normally registers this window before view removal.
        context.windows.insert(Entity::root(), Default::default());
        let first = VStack::new(&mut context, chat_panel).entity();
        context.with_current(first, |cx| {
            let visible = cx.data::<ChatState>().unwrap();
            assert_eq!(visible.input, "keep this draft");
            assert!(visible.sending);
        });
        context.remove(first);
        let second = VStack::new(&mut context, chat_panel).entity();
        context.remove(second);
        let retained = context.data::<ChatState>().unwrap();
        assert_eq!(retained.input, "keep this draft");
        assert_eq!(retained.messages.last().unwrap().text, "kept message");
        assert!(retained.sending && ticket.is_current());
        drop(context);
        assert!(!ticket.is_current());
    }
}

#[cfg(test)]
#[path = "chat_send_tests.rs"]
mod chat_send_tests;
