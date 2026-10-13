//! Control-side job ownership. Tickets never keep an editor/model alive.
//! Stop rejects future dispatch; host gestures already queued are not rolled back.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipGeneration(pub u64);

impl ClipGeneration {
    pub fn fresh() -> Self {
        Self(NEXT_ID.fetch_add(1, Ordering::Relaxed))
    }
}

struct Authority {
    active: AtomicU64,
    source: AtomicU64,
    gate: Mutex<()>,
}

#[derive(Clone)]
pub struct JobTicket {
    pub id: JobId,
    pub source: Option<ClipGeneration>,
    cancel: Arc<AtomicBool>,
    owner: Weak<Authority>,
}

impl JobTicket {
    pub fn is_current(&self) -> bool {
        !self.cancel.load(Ordering::Acquire)
            && self.owner.upgrade().is_some_and(|owner| {
                owner.active.load(Ordering::Acquire) == self.id.0
                    && owner.source.load(Ordering::Acquire)
                        == self.source.map_or(0, |source| source.0)
            })
    }

    #[cfg(test)]
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    /// Serializes cancellation with control-side mutation dispatch. This lock
    /// is never used by the audio callback and does not make host edits atomic.
    pub fn with_current<T>(&self, action: impl FnOnce() -> T) -> Option<T> {
        let owner = self.owner.upgrade()?;
        let _gate = owner.gate.lock().unwrap_or_else(|e| e.into_inner());
        self.is_current().then(action)
    }
}

pub struct JobOwner {
    authority: Arc<Authority>,
    current: Option<JobTicket>,
}

impl Default for JobOwner {
    fn default() -> Self {
        Self {
            authority: Arc::new(Authority {
                active: AtomicU64::new(0),
                source: AtomicU64::new(0),
                gate: Mutex::new(()),
            }),
            current: None,
        }
    }
}

impl JobOwner {
    pub fn start(&mut self, source: Option<ClipGeneration>) -> JobTicket {
        self.cancel();
        let ticket = JobTicket {
            id: JobId(NEXT_ID.fetch_add(1, Ordering::Relaxed)),
            source,
            cancel: Arc::new(AtomicBool::new(false)),
            owner: Arc::downgrade(&self.authority),
        };
        self.authority
            .source
            .store(source.map_or(0, |s| s.0), Ordering::Release);
        self.authority.active.store(ticket.id.0, Ordering::Release);
        self.current = Some(ticket.clone());
        ticket
    }

    pub fn cancel(&mut self) {
        let _gate = self
            .authority
            .gate
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(ticket) = self.current.take() {
            ticket.cancel.store(true, Ordering::Release);
        }
        self.authority.active.store(0, Ordering::Release);
    }

    pub fn accepts(&self, ticket: &JobTicket) -> bool {
        self.current
            .as_ref()
            .is_some_and(|current| current.id == ticket.id)
            && ticket.is_current()
    }

    pub fn finish(&mut self, ticket: &JobTicket) -> bool {
        if !self.accepts(ticket) {
            return false;
        }
        self.cancel();
        true
    }
}

impl Drop for JobOwner {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// One runtime/client per editor, shared by its stable feature models. Request
/// starts still reload configuration from disk, including external edits.
pub struct EditorServices {
    pub runtime: Option<Arc<tokio::runtime::Runtime>>,
    pub client: reqwest::Client,
}

impl Default for EditorServices {
    fn default() -> Self {
        Self {
            runtime: tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .max_blocking_threads(2)
                .enable_all()
                .build()
                .ok()
                .map(Arc::new),
            client: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(60))
                .build()
                .expect("HTTP client initialization"),
        }
    }
}

/// Nonblocking process-wide admission, including multiple plugin instances.
/// No pending work queue: callers report capacity and can retry after completion.
pub struct WorkerBudget {
    active: AtomicUsize,
    limit: usize,
}

pub static CPU_WORKERS: WorkerBudget = WorkerBudget::new(2);
pub static FILE_PICKERS: WorkerBudget = WorkerBudget::new(2);
pub static NETWORK_WORKERS: WorkerBudget = WorkerBudget::new(4);

impl WorkerBudget {
    const fn new(limit: usize) -> Self {
        Self {
            active: AtomicUsize::new(0),
            limit,
        }
    }

    pub fn try_acquire(&self) -> Option<WorkerPermit<'_>> {
        let mut current = self.active.load(Ordering::Acquire);
        loop {
            if current >= self.limit {
                return None;
            }
            match self.active.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(WorkerPermit(self)),
                Err(observed) => current = observed,
            }
        }
    }
}

pub struct WorkerPermit<'a>(&'a WorkerBudget);

impl Drop for WorkerPermit<'_> {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_restart_never_revives_old_token_or_accepts_reverse_completion() {
        let mut owner = JobOwner::default();
        let a = owner.start(None);
        owner.cancel();
        let b = owner.start(None);
        assert_ne!(a.id, b.id);
        assert!(a.cancel_flag().load(Ordering::Acquire));
        assert!(!a.is_current());
        assert!(!owner.finish(&a));
        assert!(b.is_current());
        assert!(owner.finish(&b));
    }

    #[test]
    fn replacement_and_editor_model_destruction_reject_mutation() {
        let mut owner = JobOwner::default();
        let a = owner.start(Some(ClipGeneration::fresh()));
        let b = owner.start(Some(ClipGeneration::fresh()));
        assert!(a.with_current(|| panic!("obsolete mutation")).is_none());
        assert!(b.is_current());
        drop(owner);
        assert!(
            b.with_current(|| panic!("closed editor mutation"))
                .is_none()
        );
        assert!(b.cancel_flag().load(Ordering::Acquire));
    }

    #[test]
    fn admission_is_bounded_and_released_after_worker_exit() {
        let budget = WorkerBudget::new(1);
        let permit = budget.try_acquire().unwrap();
        assert!(budget.try_acquire().is_none());
        drop(permit);
        assert!(budget.try_acquire().is_some());
    }
}
