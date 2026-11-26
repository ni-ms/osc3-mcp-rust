//! Drive Vizia model workers through their real event channel, without opening a window.
use std::sync::mpsc;
use std::time::{Duration, Instant};
use vizia_plug::vizia::{backend::BackendContext, context::EventProxy, prelude::*};

#[derive(Clone)]
struct Sender(mpsc::Sender<Event>);
impl EventProxy for Sender {
    fn send(&self, event: Event) -> Result<(), ()> {
        self.0.send(event).map_err(|_| ())
    }
    fn make_clone(&self) -> Box<dyn EventProxy> {
        Box::new(self.clone())
    }
}
pub(crate) struct WorkerEvents {
    backend: BackendContext,
    incoming: mpsc::Receiver<Event>,
}
impl WorkerEvents {
    pub fn new() -> Self {
        let (tx, incoming) = mpsc::channel();
        let mut backend = BackendContext::new(Context::new());
        backend.set_event_proxy(Box::new(Sender(tx)));
        Self { backend, incoming }
    }
    pub fn send<M: Model>(&mut self, model: &mut M, message: impl Send + 'static) {
        model.event(
            &mut EventContext::new(self.backend.context()),
            &mut Event::new(message),
        );
    }
    pub fn until<M: Model>(&mut self, model: &mut M, done: impl Fn(&M) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done(model) {
            let mut event = self
                .incoming
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("worker did not complete");
            model.event(&mut EventContext::new(self.backend.context()), &mut event);
        }
    }
}
