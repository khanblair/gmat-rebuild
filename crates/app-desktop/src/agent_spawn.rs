//! Starting the agent's background threads and tasks: the session thread, the run follower,
//! and the stop limit a stop waits for the session thread with.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use agent::{
    ActionTools, ApprovalDesk, QuestionDesk, SessionLink, SessionOutcome, StopHandle, ViewDesk,
};
use app_core::actions::ActionSession;
use gpui_kit::{Context, Task};
use tokio::sync::oneshot;

use crate::{
    agent_jobs::{SESSION_STOP_WAIT, WorkerJob, follow_session_runs, run_worker},
    shell::MainWindow,
};

/// Test-only: how long a stop waits for the session thread. The app never sets it.
#[cfg(test)]
pub struct AgentStopWait(pub Duration);

#[cfg(test)]
impl gpui_kit::Global for AgentStopWait {}

/// How long a stop waits for the session thread: a test's shorter limit, if it set one.
#[cfg(test)]
pub(crate) fn stop_wait(cx: &gpui_kit::App) -> Duration {
    cx.try_global::<AgentStopWait>()
        .map_or(SESSION_STOP_WAIT, |wait| wait.0)
}

/// The app's stop limit.
#[cfg(not(test))]
pub(crate) fn stop_wait(_cx: &gpui_kit::App) -> Duration {
    SESSION_STOP_WAIT
}

/// Starts the session thread. It runs the session, clears `running`, then reports the result.
/// Returns `false` when the thread could not start.
pub(crate) fn spawn_session_thread(
    worker: WorkerJob,
    link: SessionLink,
    done_tx: oneshot::Sender<Result<SessionOutcome, String>>,
    running: Arc<AtomicBool>,
) -> bool {
    std::thread::Builder::new()
        .name("agent-session".to_owned())
        .spawn(move || {
            let result = run_worker(&worker, &link);
            drop(link);
            running.store(false, Ordering::SeqCst);
            let _ = done_tx.send(result);
        })
        .is_ok()
}

/// Follows the runs one session starts. The task lives as long as the returned handle.
pub(crate) fn spawn_run_follower(
    cx: &mut Context<MainWindow>,
    tools: Arc<ActionTools>,
    running: Arc<AtomicBool>,
    generation: u64,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        follow_session_runs(this, cx, tools, running, generation).await;
    })
}

/// The tools of one turn. Approvals, questions and view requests are answered through the
/// given desks.
pub(crate) fn turn_tools(
    session: &Arc<ActionSession>,
    desk: &ApprovalDesk,
    stop: &StopHandle,
    questions: &QuestionDesk,
    views: &ViewDesk,
) -> Arc<ActionTools> {
    Arc::new(
        ActionTools::new(session.agent_handle(), desk.clone(), stop.clone())
            .with_questions(questions.clone())
            .with_views(views.clone()),
    )
}
