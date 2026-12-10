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
        height: 28px;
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
        width: 52px;
        height: 26px;
        background-color: #e1dcf4;
        border: 1px solid #b6accf;
        corner-radius: 4px;
        color: #514664;
        alignment: center;
    }
    .chat-iconbtn:hover { border-color: #6241b8; color: #261d40; }
    .chat-transcript {
        width: 1s;
        height: 1s;
        min-width: 0px;
        min-height: 0px;
        background-color: #faf8ff;
        border: 1px solid #b6accf;
        corner-radius: 8px;
        padding: 8px;
    }
    .chat-msg {
        width: 1s;
        min-width: 0px;
        gap: 3px;
        padding: 8px;
        margin-bottom: 8px;
        background-color: #f0ecfb;
        border: 1px solid #ddd6ef;
        corner-radius: 8px;
    }
    .chat-role {
        font-size: 9px;
        font-weight: 700;
        color: #6241b8;
        text-transform: uppercase;
    }
    .chat-text {
        color: #261d40;
        font-size: 11px;
        line-height: 1.4;
        width: 1s;
        min-width: 0px;
        text-wrap: wrap;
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
    .chat-inputrow {
        height: 30px;
        gap: 8px;
        width: 1s;
        min-width: 0px;
        alignment: center;
    }
    .chat-input {
        background-color: #faf8ff;
        border: 1px solid #b6accf;
        corner-radius: 6px;
        color: #261d40;
        font-size: 11px;
        height: 30px;
        min-width: 0px;
        padding-left: 8px;
        padding-right: 8px;
    }
    .chat-input:focus-visible { border-color: #6241b8; }
    .chat-send {
        height: 30px;
        min-width: 64px;
        background-color: #6241b8;
        corner-radius: 6px;
        color: #ffffff;
        font-size: 11px;
        padding-left: 14px;
        padding-right: 14px;
        alignment: center;
    }
    .chat-send:hover { background-color: #5232a4; }
    .chat-stop {
        height: 30px;
        min-width: 64px;
        background-color: #f9d9df;
        border: 1px solid #F43F5E;
        corner-radius: 6px;
        color: #702639;
        font-size: 11px;
        padding-left: 14px;
        padding-right: 14px;
        alignment: center;
    }
    .chat-stop:hover { background-color: #F43F5E; color: #eeeafa; }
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
    .action-toolbar {
        width: 1s;
        min-width: 0px;
        gap: 6px;
        alignment: center;
    }
    .action-scroll {
        width: 1s;
        min-width: 0px;
        height: 30px;
    }
    .action-row {
        min-width: 0px;
        gap: 6px;
        alignment: center;
        height: 28px;
    }
    .action-group {
        gap: 4px;
        alignment: center;
        min-width: 0px;
    }
    .action-sep {
        width: 1px;
        height: 18px;
        background-color: #cfc6e4;
    }
    .action-btn {
        height: 24px;
        background-color: #e1dcf4;
        border: 1px solid #b6accf;
        corner-radius: 4px;
        color: #514664;
        font-size: 10px;
        padding-left: 8px;
        padding-right: 8px;
        alignment: center;
    }
    .action-btn:hover { border-color: #6241b8; color: #261d40; }
    .action-btn.primary {
        background-color: #ece7fb;
    }
    .locks-line {
        color: #7a3d52;
        font-size: 9px;
        min-height: 14px;
        width: 1s;
        min-width: 0px;
        alignment: left;
        text-wrap: wrap;
    }
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Data)]
pub enum Role {
    User,
    Assistant,
    Tool,
}

fn role_label(role: Role) -> &'static str {
    match role {
        Role::User => "You",
        Role::Assistant => "AI",
        Role::Tool => "•",
    }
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

/// Disposable view binding the model installed at editor scope.
pub fn chat_panel(cx: &mut Context) {
    VStack::new(cx, |cx| {
        HStack::new(cx, |cx| {
            Label::new(cx, "AI SYNTH AGENT").class("chat-title");
            Button::new(cx, |cx| Label::new(cx, "Clear"))
                .on_press(|cx| cx.emit(ChatEvent::Clear))
                .class("chat-iconbtn")
                .width(Pixels(52.0));
        })
        .class("chat-header");

        // Prompt chips (scroll horizontally when space is tight).
        ScrollView::new(cx, |cx| {
            HStack::new(cx, |cx| {
                for (label, prompt) in [
                    (
                        "Warmer",
                        "Make the sound warmer and softer without changing the overall level too much.",
                    ),
                    ("Brighter", "Make the sound brighter and more present."),
                    ("Wider", "Make the sound wider and more spacious."),
                    ("More punch", "Make the sound more punchy and percussive."),
                    ("Darker pad", "Turn this into a darker, slower pad."),
                ] {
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

        // Compact toolbar: undo / A-B snapshots / locks in one row.
        ScrollView::new(cx, |cx| {
            HStack::new(cx, |cx| {
                HStack::new(cx, |cx| {
                    Button::new(cx, |cx| Label::new(cx, "Undo"))
                        .on_press(|cx| cx.emit(ChatEvent::Undo))
                        .class("action-btn")
                        .class("primary");
                })
                .class("action-group")
                .width(Auto);

                Element::new(cx).class("action-sep");

                HStack::new(cx, |cx| {
                    Button::new(cx, |cx| Label::new(cx, "Save A"))
                        .on_press(|cx| cx.emit(ChatEvent::SnapshotA))
                        .class("action-btn");
                    Button::new(cx, |cx| Label::new(cx, "Save B"))
                        .on_press(|cx| cx.emit(ChatEvent::SnapshotB))
                        .class("action-btn");
                    Button::new(cx, |cx| Label::new(cx, "A"))
                        .on_press(|cx| cx.emit(ChatEvent::RestoreA))
                        .class("action-btn");
                    Button::new(cx, |cx| Label::new(cx, "B"))
                        .on_press(|cx| cx.emit(ChatEvent::RestoreB))
                        .class("action-btn");
                })
                .class("action-group")
                .width(Auto);

                Element::new(cx).class("action-sep");

                HStack::new(cx, |cx| {
                    Button::new(cx, |cx| Label::new(cx, "Lock changed"))
                        .on_press(|cx| cx.emit(ChatEvent::LockChanged))
                        .class("action-btn");
                    Button::new(cx, |cx| Label::new(cx, "Lock name"))
                        .on_press(|cx| cx.emit(ChatEvent::LockInput))
                        .class("action-btn");
                    Button::new(cx, |cx| Label::new(cx, "Unlock all"))
                        .on_press(|cx| cx.emit(ChatEvent::UnlockAll))
                        .class("action-btn");
                })
                .class("action-group")
                .width(Auto);
            })
            .class("action-row")
            .width(Auto)
            .min_width(Pixels(0.0));
        })
        .class("action-scroll")
        .height(Pixels(30.0))
        .width(Stretch(1.0))
        .min_width(Pixels(0.0));

        Label::new(cx, ChatState::lock_status)
            .class("locks-line")
            .width(Stretch(1.0));

        let transcript = ScrollView::new(cx, |cx| {
            List::new(cx, ChatState::messages, |cx, _, item| {
                VStack::new(cx, |cx| {
                    Label::new(cx, item.map(|m| role_label(m.role).to_string())).class("chat-role");
                    Label::new(cx, item.map(|m| m.text.clone()))
                        .class("chat-text")
                        .width(Stretch(1.0))
                        .min_width(Pixels(0.0));
                })
                .class("chat-msg")
                .width(Stretch(1.0))
                .min_width(Pixels(0.0));
            })
            .width(Stretch(1.0))
            .min_width(Pixels(0.0));
        })
        .class("chat-transcript")
        .width(Stretch(1.0))
        .height(Stretch(1.0))
        .min_width(Pixels(0.0))
        .min_height(Pixels(0.0))
        .entity();

        // Auto-scroll the transcript to the newest message. Each `Send`,
        // `ToolLog`, and `Receive` pushes onto `messages`, so binding to its
        // length pins the view to the bottom as the agent streams tool logs and
        // its final reply. `SetY(1.0)` is normalized progress, so it lands at the
        // bottom regardless of the (post-layout) content height.
        Binding::new(cx, ChatState::messages.map(|m| m.len()), move |cx, _len| {
            cx.emit_to(transcript, ScrollEvent::SetY(1.0));
        });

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
