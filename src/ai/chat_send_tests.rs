use super::*;
use crate::{
    ai::llm::{AiConfig, AiProvider},
    jobs::WorkerBudget,
    tests::{support::mock_chat_server, ui_workers::WorkerEvents},
};
static AVAILABLE: WorkerBudget = WorkerBudget::new(64);
static UNAVAILABLE: WorkerBudget = WorkerBudget::new(0);
#[test]
fn send_keeps_draft_when_settings_runtime_or_network_capacity_are_unavailable() {
    let mut events = WorkerEvents::new();
    let mut state = ChatState::new(
        Default::default(),
        Arc::new(EditorServices {
            network_workers: &AVAILABLE,
            load_config: Arc::new(AiConfig::default),
            ..Default::default()
        }),
    );
    events.send(&mut state, ChatEvent::EditInput("hello".into()));
    events.send(&mut state, ChatEvent::Send);
    assert!(state.messages.last().unwrap().text.contains("API key"));
    let services = Arc::get_mut(&mut state.services).unwrap();
    services.load_config = Arc::new(|| AiConfig {
        provider: AiProvider::Ollama,
        ..Default::default()
    });
    services.network_workers = &UNAVAILABLE;
    events.send(&mut state, ChatEvent::Send);
    assert!(state.status.contains("workers are busy"));
    Arc::get_mut(&mut state.services).unwrap().runtime = None;
    events.send(&mut state, ChatEvent::Send);
    assert!(state.status.contains("runtime unavailable"));
    assert_eq!(state.input, "hello");
}
#[test]
fn send_replaces_pending_status_with_the_provider_reply() {
    let (url, server) = mock_chat_server(vec![(
        200,
        r#"{"choices":[{"message":{"content":"Ready."}}]}"#.into(),
    )]);
    let mut events = WorkerEvents::new();
    let mut state = ChatState::new(
        Default::default(),
        Arc::new(EditorServices {
            network_workers: &AVAILABLE,
            load_config: Arc::new(move || AiConfig {
                provider: AiProvider::Ollama,
                ollama_url: url.clone(),
                ..Default::default()
            }),
            ..Default::default()
        }),
    );
    events.send(&mut state, ChatEvent::EditInput(" hello ".into()));
    events.send(&mut state, ChatEvent::Send);
    assert!(state.sending);
    assert!(state.input.is_empty());
    events.until(&mut state, |s| !s.sending);
    assert_eq!(state.messages.last().unwrap().text, "Ready.");
    assert_eq!(server.join().unwrap().len(), 1);
}

#[test]
fn chat_panel_offers_send_when_idle_and_stop_while_waiting() {
    for sending in [false, true] {
        let mut cx = Context::new();
        let mut state = ChatState::new(Default::default(), Default::default());
        state.sending = sending;
        state.build(&mut cx);
        chat_panel(&mut cx);
        let cx = EventContext::new(&mut cx);
        assert_eq!(
            cx.get_entities_by_class("chat-stop").len(),
            usize::from(sending)
        );
        assert_eq!(
            cx.get_entities_by_class("chat-send").len(),
            usize::from(!sending)
        );
    }
}

#[test]
fn chat_acknowledges_current_commands_and_rejects_superseded_ones() {
    use crate::ai::tools::{CommandOutcome, CommandRequest};
    let mut state = ChatState::new(Default::default(), Default::default());
    let old = state.jobs.start(None);
    let current = state.jobs.start(None);
    let mut events = WorkerEvents::new();
    for (ticket, outcome) in [
        (old, CommandOutcome::Cancelled),
        (current, CommandOutcome::Queued),
    ] {
        let (request, reply) = CommandRequest::new(&ticket, vec![]);
        events.send(&mut state, ChatEvent::Command(request));
        assert_eq!(reply.blocking_recv().unwrap(), outcome);
    }
}
