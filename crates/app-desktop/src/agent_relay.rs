//! Passes one agent session's events and outcome to the window, and rejects a request in the
//! session off the interface thread.

use std::sync::Arc;

use agent::{SessionEvent, SessionOutcome};
use app_core::actions::ActionSession;
use gpui_kit::Context;
use tokio::sync::{mpsc, oneshot};

use crate::{agent_wiring::background_then, shell::MainWindow};

/// Rejects a request in the session, off the interface thread.
pub(crate) fn reject_in_session(
    cx: &mut Context<MainWindow>,
    session: Arc<ActionSession>,
    request_id: String,
) {
    background_then(cx, move || session.reject(&request_id), |_, _, _| {}).detach();
}

/// Passes session events to the window until the session ends, then passes its outcome.
pub(crate) async fn relay_events(
    this: gpui_kit::WeakEntity<MainWindow>,
    cx: &mut gpui_kit::AsyncApp,
    generation: u64,
    mut events_rx: mpsc::UnboundedReceiver<SessionEvent>,
    done_rx: oneshot::Receiver<Result<SessionOutcome, String>>,
) {
    while let Some(event) = events_rx.recv().await {
        if this
            .update(cx, |this, cx| this.agent_event(generation, event, cx))
            .is_err()
        {
            return;
        }
    }
    let outcome = done_rx
        .await
        .unwrap_or_else(|_| Err("The agent session stopped without a result.".to_owned()));
    let _ = this.update(cx, |this, cx| this.agent_finished(generation, outcome, cx));
}
