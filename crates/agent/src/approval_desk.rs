//! The channel the app uses to answer approval requests from the agent.
//!
//! The agent holds no `ActionSession`. The app does: it learns of a request
//! from the session's `ApprovalNeeded` event (which the agent sends only after
//! it has registered the request here), and then answers on this desk.
//! Approving hands in a future that calls `ActionSession::approve`; the agent
//! awaits it only after its session has moved to `running-tool`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use app_core::actions::{ActionError, ActionOutput};
use futures::future::BoxFuture;
use tokio::sync::oneshot;

/// The future an approval carries. Awaiting it runs the action.
pub type ApprovedAction = BoxFuture<'static, Result<ActionOutput, ActionError>>;

pub(crate) enum Answer {
    Approved(ApprovedAction),
    Rejected(String),
    Cancelled(String),
}

/// Cloneable handle the app uses to decide pending requests, by request id.
///
/// Each method returns `true` only when a waiting agent received the answer.
/// An id the agent does not wait for (never registered, already answered, or
/// its turn was stopped) gives `false`; the app should then reject the
/// request in its own session.
#[derive(Clone, Default)]
pub struct ApprovalDesk {
    waiting: Arc<Mutex<HashMap<String, oneshot::Sender<Answer>>>>,
}

impl ApprovalDesk {
    pub fn new() -> Self {
        Self::default()
    }

    /// Approve with the future that runs the action, normally one that calls
    /// `ActionSession::approve` off the interface thread.
    pub fn approve(&self, request_id: &str, action: ApprovedAction) -> bool {
        self.answer(request_id, Answer::Approved(action))
    }

    /// The user said no. The app also calls `ActionSession::reject`.
    pub fn reject(&self, request_id: &str) -> bool {
        self.answer(request_id, Answer::Rejected("rejected by the user".into()))
    }

    /// Withdraw one request, for example after a mode change dropped it.
    pub fn cancel(&self, request_id: &str) -> bool {
        self.answer(request_id, Answer::Cancelled(cancelled_text()))
    }

    /// Withdraw every request that waits. Call it after a mode change, which
    /// drops the session's pending requests.
    pub fn cancel_all(&self) {
        let mut waiting = self.lock();
        for (_, tx) in waiting.drain() {
            // A dropped receiver means the turn was stopped; nothing to tell.
            let _ = tx.send(Answer::Cancelled(cancelled_text()));
        }
    }

    /// Called by the agent before it shows a request to the app.
    pub(crate) fn wait_for(&self, request_id: &str) -> oneshot::Receiver<Answer> {
        let (tx, rx) = oneshot::channel();
        let mut waiting = self.lock();
        waiting.retain(|_, tx| !tx.is_closed());
        waiting.insert(request_id.to_string(), tx);
        rx
    }

    fn answer(&self, request_id: &str, answer: Answer) -> bool {
        let tx = self.lock().remove(request_id);
        match tx {
            Some(tx) => tx.send(answer).is_ok(),
            None => false,
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, oneshot::Sender<Answer>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn cancelled_text() -> String {
    "the request was cancelled before it was decided".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action() -> ApprovedAction {
        Box::pin(async { Err(ActionError::LockPoisoned) })
    }

    #[test]
    fn answer_to_an_unknown_id_is_refused() {
        let desk = ApprovalDesk::new();
        assert!(!desk.approve("nobody", action()));
        assert!(!desk.reject("nobody"));
    }

    #[test]
    fn second_answer_to_the_same_id_is_refused() {
        let desk = ApprovalDesk::new();
        let mut rx = desk.wait_for("req-1");
        assert!(desk.approve("req-1", action()));
        assert!(matches!(rx.try_recv(), Ok(Answer::Approved(_))));
        assert!(!desk.approve("req-1", action()));
        assert!(!desk.reject("req-1"));
    }

    #[test]
    fn stale_id_after_a_stopped_turn_is_refused() {
        let desk = ApprovalDesk::new();
        // The first turn is stopped: its receiver is dropped, the request is never answered.
        drop(desk.wait_for("req-old"));
        // A later request registers and prunes the closed slot of the old one.
        let mut rx = desk.wait_for("req-new");
        assert!(!desk.approve("req-old", action()));
        assert!(!desk.reject("req-old"));
        assert!(desk.approve("req-new", action()));
        assert!(matches!(rx.try_recv(), Ok(Answer::Approved(_))));
    }

    #[test]
    fn answer_before_registration_is_refused() {
        let desk = ApprovalDesk::new();
        assert!(!desk.approve("req-late", action()));
        let _rx = desk.wait_for("req-late");
        assert!(desk.reject("req-late"));
    }
}
