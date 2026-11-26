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
        padding: 12px;
        gap: 8px;
        background-color: #0A0A0C;
    }
    .chat-header {
        height: 24px;
        gap: 8px;
        alignment: center;
    }
    .chat-title {
        color: #F8FAFC;
        font-size: 12px;
        font-weight: 700;
        width: 1s;
    }
    .chat-iconbtn {
        width: 28px;
        height: 24px;
        background-color: #1C1C22;
        border: 1px solid #2D2D34;
        corner-radius: 4px;
        color: #94A3B8;
        alignment: center;
    }
    .chat-iconbtn:hover { border-color: #6366F1; }
    .chat-transcript {
        height: 1s;
        background-color: #121216;
        border: 1px solid #2D2D34;
        corner-radius: 6px;
        padding: 8px;
    }
    .chat-msg { gap: 2px; padding-bottom: 8px; }
    .chat-role {
        font-size: 9px;
        font-weight: 700;
        color: #6366F1;
        text-transform: uppercase;
    }
    .chat-text {
        color: #E5E7EB;
        font-size: 11px;
        line-height: 1.4;
    }
    .chat-status {
        color: #94A3B8;
        font-size: 10px;
        height: 12px;
    }
    .chat-inputrow { height: 28px; gap: 6px; }
    .chat-input {
        background-color: #0F1115;
        border: 1px solid #2D2D34;
        corner-radius: 4px;
        color: #F8FAFC;
        font-size: 11px;
        height: 28px;
        padding-left: 8px;
    }
    .chat-input:focus-visible { border-color: #6366F1; }
    .chat-send {
        height: 28px;
        background-color: #6366F1;
        corner-radius: 4px;
        color: #F8FAFC;
        font-size: 11px;
        padding-left: 12px;
        padding-right: 12px;
        alignment: center;
    }
    .chat-send:hover { background-color: #818CF8; }
    .chat-stop {
        height: 28px;
        background-color: #3F1D2B;
        border: 1px solid #F43F5E;
        corner-radius: 4px;
        color: #FDA4AF;
        font-size: 11px;
        padding-left: 12px;
        padding-right: 12px;
        alignment: center;
    }
    .chat-stop:hover { background-color: #F43F5E; color: #0A0A0C; }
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
}

impl Model for ChatState {
    fn event(&mut self, cx: &mut EventContext, event: &mut Event) {
        event.map(|ev: &ChatEvent, _meta| match ev {
            ChatEvent::EditInput(s) => self.input = s.clone(),
            ChatEvent::Stop => {
                self.jobs.cancel();
                self.sending = false;
                self.status.clear();
                self.messages.push(ChatMessage {
                    role: Role::Tool,
                    text: "⏹ Stopped.".into(),
                });
            }
            ChatEvent::Clear => {
                self.jobs.cancel();
                self.sending = false;
                self.status.clear();
                self.messages = vec![greeting()];
            }
            ChatEvent::Command(request) => {
                if self.jobs.accepts(&request.ticket) {
                    request.handle_ui(cx, &self.params);
                } else {
                    request.reject();
                }
            }
            ChatEvent::Receive(ticket, text) => {
                if !self.jobs.finish(ticket) {
                    return;
                }
                self.sending = false;
                self.status.clear();
                self.messages.push(ChatMessage {
                    role: Role::Assistant,
                    text: text.clone(),
                });
            }
            ChatEvent::ToolLog(ticket, text) => {
                if self.jobs.accepts(ticket) {
                    self.messages.push(ChatMessage {
                        role: Role::Tool,
                        text: text.clone(),
                    });
                }
            }
            ChatEvent::Send => {
                let text = self.input.trim().to_string();
                if text.is_empty() || self.sending {
                    return;
                }
                let cfg = (self.services.load_config)();
                if let Some(err) = cfg.readiness_error() {
                    self.messages.push(ChatMessage {
                        role: Role::Assistant,
                        text: err,
                    });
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
                self.input.clear();
                self.messages.push(ChatMessage {
                    role: Role::User,
                    text,
                });
                self.sending = true;
                self.status = "Thinking…".into();
                let ticket = self.jobs.start(None);
                let params = self.params.clone();
                let services = self.services.clone();
                let convo = self
                    .messages
                    .iter()
                    .map(|m| (m.role, m.text.clone()))
                    .collect();
                cx.spawn(move |proxy| {
                    let _permit = permit;
                    rt.block_on(super::llm::run_conversation(
                        proxy,
                        &params,
                        &cfg,
                        convo,
                        ticket,
                        &services.client,
                    ));
                });
            }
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
        }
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
                .width(Pixels(44.0));
        })
        .class("chat-header");

        let transcript = ScrollView::new(cx, |cx| {
            List::new(cx, ChatState::messages, |cx, _, item| {
                VStack::new(cx, |cx| {
                    Label::new(cx, item.map(|m| role_label(m.role).to_string())).class("chat-role");
                    Label::new(cx, item.map(|m| m.text.clone()))
                        .class("chat-text")
                        .width(Stretch(1.0));
                })
                .class("chat-msg");
            });
        })
        .class("chat-transcript")
        .entity();

        // Auto-scroll the transcript to the newest message. Each `Send`,
        // `ToolLog`, and `Receive` pushes onto `messages`, so binding to its
        // length pins the view to the bottom as the agent streams tool logs and
        // its final reply. `SetY(1.0)` is normalized progress, so it lands at the
        // bottom regardless of the (post-layout) content height.
        Binding::new(cx, ChatState::messages.map(|m| m.len()), move |cx, _len| {
            cx.emit_to(transcript, ScrollEvent::SetY(1.0));
        });

        Label::new(cx, ChatState::status).class("chat-status");

        HStack::new(cx, |cx| {
            Textbox::new(cx, ChatState::input)
                .class("chat-input")
                .width(Stretch(1.0))
                .on_edit(|cx, text| cx.emit(ChatEvent::EditInput(text)))
                .on_submit(|cx, _, _| cx.emit(ChatEvent::Send));
            // While a request is in flight the button becomes a Stop control.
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
    .class("chat-root");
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
