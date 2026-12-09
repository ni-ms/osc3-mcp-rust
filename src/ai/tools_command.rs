//! Bounded, identified parameter commands shared by the AI surfaces.

use crate::SineParams;
use crate::jobs::JobTicket;
use crate::parameter_access::ParameterWrite;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::oneshot;
use vizia_plug::vizia::prelude::*;
use vizia_plug::widgets::RawParamEvent;

use super::APPLICATION_TIMEOUT;
use crate::ai::chat_ui::ChatEvent;
use crate::audio_copy::ui::AudioCopyEvent;

#[derive(Clone, Copy)]
pub enum CommandTarget {
    Chat,
    AudioCopy,
}

impl CommandTarget {
    pub(super) fn emit_command(
        self,
        proxy: &mut ContextProxy,
        request: Arc<CommandRequest>,
    ) -> Result<(), String> {
        let result = match self {
            Self::Chat => proxy.emit(ChatEvent::Command(request)),
            Self::AudioCopy => proxy.emit(AudioCopyEvent::Command(request)),
        };
        result.map_err(|_| "editor command delivery failed".to_string())
    }

    pub(super) fn log(self, proxy: &mut ContextProxy, ticket: &JobTicket, text: String) {
        if !ticket.is_current() {
            return;
        }
        let _ = match self {
            Self::Chat => proxy.emit(ChatEvent::ToolLog(ticket.clone(), text)),
            Self::AudioCopy => proxy.emit(AudioCopyEvent::Status(ticket.clone(), text)),
        };
    }
}

#[derive(Debug, PartialEq)]
pub enum CommandOutcome {
    Queued,
    Applied,
    Failed(String),
    TimedOut(String),
    Cancelled,
}

impl CommandOutcome {
    pub fn value(&self) -> Value {
        match self {
            Self::Queued => json!({"status":"queued"}),
            Self::Applied => {
                json!({"status":"applied", "confirmation":"observed_parameter_values"})
            }
            Self::Failed(error) => json!({"status":"failed", "error":error}),
            Self::TimedOut(error) => json!({"status":"timed_out", "error":error}),
            Self::Cancelled => {
                json!({"status":"cancelled", "error":"operation is no longer current"})
            }
        }
    }
}

/// A bounded, identified batch. UI handling acknowledges *queueing* only;
/// the worker separately observes live parameter values before reporting apply.
pub struct CommandRequest {
    pub ticket: JobTicket,
    pub(super) writes: Vec<ParameterWrite>,
    pub(super) deadline: Instant,
    reply: Mutex<Option<oneshot::Sender<CommandOutcome>>>,
}

impl CommandRequest {
    pub(crate) fn new(
        ticket: &JobTicket,
        writes: Vec<ParameterWrite>,
    ) -> (Arc<Self>, oneshot::Receiver<CommandOutcome>) {
        let (reply, receiver) = oneshot::channel();
        (
            Arc::new(Self {
                ticket: ticket.clone(),
                writes,
                deadline: Instant::now() + APPLICATION_TIMEOUT,
                reply: Mutex::new(Some(reply)),
            }),
            receiver,
        )
    }

    pub fn handle_ui(&self, cx: &mut EventContext, params: &SineParams) {
        self.execute(params, |event| cx.emit(event));
    }

    /// The callback is the existing GUI/host gesture route. It is invoked only
    /// after identity, deadline and every member of the batch are validated.
    pub fn execute(&self, params: &SineParams, mut emit: impl FnMut(RawParamEvent)) {
        let Some(reply) = self.reply.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        // If dispatch timed out before UI delivery, do not apply it later.
        if reply.is_closed() {
            return;
        }
        let outcome = self
            .ticket
            .with_current(|| {
                if Instant::now() >= self.deadline {
                    return CommandOutcome::TimedOut("editor command deadline expired".into());
                }
                let writes: Result<Vec<_>, _> = self
                    .writes
                    .iter()
                    .map(|write| ParameterWrite::new(params, write.name(), write.value()))
                    .collect();
                let writes = match writes {
                    Ok(writes) => writes,
                    Err(error) => return CommandOutcome::Failed(error),
                };
                for write in writes {
                    // Every write was just validated against this parameter owner.
                    if let Err(error) = write.emit(params, &mut emit) {
                        return CommandOutcome::Failed(error);
                    }
                }
                CommandOutcome::Queued
            })
            .unwrap_or(CommandOutcome::Cancelled);
        let _ = reply.send(outcome);
    }

    pub fn reject(&self) {
        if let Some(reply) = self.reply.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = reply.send(CommandOutcome::Cancelled);
        }
    }
}
