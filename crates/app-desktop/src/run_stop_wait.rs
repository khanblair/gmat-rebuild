//! In-flight start and stop coordination with bounded background cleanup.
//!
//! `ActionSession` holds `RunRegistry`, whose `Drop` joins follow threads
//! synchronously. All `run.start`, `run.stop`, and session drops therefore run
//! on dedicated OS threads and are awaited with strict timer bounds so neither
//! the interface thread nor a close/quit path can block indefinitely.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use app_core::actions::{ActionOutput, ActionSession};
use gpui_kit::BackgroundExecutor;
use serde_json::json;

use crate::run_controller::{StoppedRun, read_log_once, read_status_once};

const START_POLL_INTERVAL: Duration = Duration::from_millis(10);
const STOP_POLL_INTERVAL: Duration = Duration::from_millis(25);
const START_WAIT_ATTEMPTS: usize = 300;
const STOP_WAIT_ATTEMPTS: usize = 240;
const ERROR_STOP_WAIT_ATTEMPTS: usize = 20;
const DROP_WAIT_ATTEMPTS: usize = 40;

struct StartSlotState {
    done: bool,
    stop_on_arrival: bool,
    stop_sent: bool,
    run_id: Option<String>,
    result: Option<Result<String, String>>,
}

/// Result taken from a completed [`StartSlot`].
pub(crate) struct StartOutcome {
    pub(crate) result: Result<String, String>,
    pub(crate) stop_requested: bool,
    pub(crate) stop_sent: bool,
}

/// Shared state for an in-flight `run.start` call running on an OS thread.
pub(crate) struct StartSlot {
    state: Mutex<StartSlotState>,
}

impl StartSlot {
    pub(crate) fn spawn(session: Arc<ActionSession>, rel: String) -> Arc<Self> {
        let slot = Arc::new(Self {
            state: Mutex::new(StartSlotState {
                done: false,
                stop_on_arrival: false,
                stop_sent: false,
                run_id: None,
                result: None,
            }),
        });
        let worker_slot = Arc::clone(&slot);
        let spawn = thread::Builder::new()
            .name("run-start".to_owned())
            .spawn(move || finish_start_thread(&session, &rel, &worker_slot));
        if let Err(err) = spawn {
            let mut guard = lock_slot(&slot.state);
            guard.done = true;
            guard.result = Some(Err(format!("Could not start run thread: {err}")));
        }
        slot
    }

    /// Requests that the run be stopped as soon as `run.start` returns.
    pub(crate) fn request_stop(&self) {
        lock_slot(&self.state).stop_on_arrival = true;
    }

    pub(crate) fn stop_requested(&self) -> bool {
        lock_slot(&self.state).stop_on_arrival
    }

    pub(crate) fn is_done(&self) -> bool {
        lock_slot(&self.state).done
    }

    /// Takes the start result once `done` is true.
    pub(crate) fn take_result(&self) -> Option<StartOutcome> {
        let mut guard = lock_slot(&self.state);
        let result = guard.result.take()?;
        Some(StartOutcome {
            result,
            stop_requested: guard.stop_on_arrival,
            stop_sent: guard.stop_sent,
        })
    }

    /// Returns `(run_id, stop_already_sent)` after waiting for start to settle.
    fn started_run_info(&self) -> (Option<String>, bool) {
        let guard = lock_slot(&self.state);
        (guard.run_id.clone(), guard.stop_sent)
    }

    /// Waits for `run.start` to finish (used by the normal foreground waiter).
    pub(crate) async fn wait_done(&self, bg: &BackgroundExecutor) {
        while !self.is_done() {
            bg.timer(START_POLL_INTERVAL).await;
        }
    }

    /// Waits up to a bounded time for `run.start` to finish during stop/close.
    pub(crate) async fn wait_done_bounded(&self, bg: &BackgroundExecutor) {
        for _ in 0..START_WAIT_ATTEMPTS {
            if self.is_done() {
                return;
            }
            bg.timer(START_POLL_INTERVAL).await;
        }
    }
}

fn finish_start_thread(session: &Arc<ActionSession>, rel: &str, slot: &StartSlot) {
    let result = run_start_blocking(session, rel);
    let stop_now = {
        let mut guard = lock_slot(&slot.state);
        let should_stop = guard.stop_on_arrival;
        let run_id = result.as_ref().ok().cloned();
        guard.run_id = run_id.clone();
        guard.result = Some(result);
        if should_stop && run_id.is_some() {
            guard.stop_sent = true;
            run_id
        } else {
            None
        }
    };
    if let Some(run_id) = stop_now {
        let _ = run_stop_blocking(session, &run_id);
    }
    lock_slot(&slot.state).done = true;
}

/// Result of an in-flight `run.stop` OS thread.
pub(crate) struct StopCall {
    done: AtomicBool,
    result: Mutex<Option<Result<(), String>>>,
}

impl StopCall {
    pub(crate) fn spawn(session: Arc<ActionSession>, run_id: String) -> Arc<Self> {
        let call = Arc::new(Self {
            done: AtomicBool::new(false),
            result: Mutex::new(None),
        });
        let worker = Arc::clone(&call);
        let spawn = thread::Builder::new()
            .name("run-stop".to_owned())
            .spawn(move || {
                let res = run_stop_blocking(&session, &run_id);
                *lock_slot(&worker.result) = Some(res);
                worker.done.store(true, Ordering::Release);
            });
        if let Err(err) = spawn {
            *lock_slot(&call.result) = Some(Err(format!("Could not start stop thread: {err}")));
            call.done.store(true, Ordering::Release);
        }
        call
    }

    pub(crate) async fn wait_bounded(&self, bg: &BackgroundExecutor) -> Result<(), String> {
        for _ in 0..STOP_WAIT_ATTEMPTS {
            if self.done.load(Ordering::Acquire) {
                return lock_slot(&self.result)
                    .take()
                    .unwrap_or_else(|| Err("Stop result missing.".to_owned()));
            }
            bg.timer(STOP_POLL_INTERVAL).await;
        }
        Err("Timed out waiting for stop request.".to_owned())
    }
}

struct StopWaitState {
    done: bool,
    final_record: Option<StoppedRun>,
}

/// Shared handle for an in-progress stop + bounded session drop.
///
/// Close, quit, `on_app_quit`, and a second `open_mission` all await the same
/// `StopWait` instead of cancelling or skipping it.
pub(crate) struct StopWait {
    state: Mutex<StopWaitState>,
}

pub(crate) struct StopRequest {
    pub(crate) prev_stop: Option<Arc<StopWait>>,
    pub(crate) starting: Option<Arc<StartSlot>>,
    pub(crate) session: Option<Arc<ActionSession>>,
    pub(crate) live_run_id: Option<String>,
}

impl StopWait {
    pub(crate) fn spawn(request: StopRequest, bg: &BackgroundExecutor) -> Arc<Self> {
        let wait = Arc::new(Self {
            state: Mutex::new(StopWaitState {
                done: false,
                final_record: None,
            }),
        });
        let handle = Arc::clone(&wait);
        let bg_clone = bg.clone();
        bg.spawn(async move {
            let record = execute_stop_request(request, &bg_clone).await;
            let mut guard = lock_slot(&handle.state);
            guard.final_record = record;
            guard.done = true;
        })
        .detach();
        wait
    }

    pub(crate) fn is_done(&self) -> bool {
        lock_slot(&self.state).done
    }

    pub(crate) async fn wait(&self, bg: &BackgroundExecutor) -> Option<StoppedRun> {
        while !self.is_done() {
            bg.timer(STOP_POLL_INTERVAL).await;
        }
        lock_slot(&self.state).final_record.clone()
    }
}

async fn execute_stop_request(request: StopRequest, bg: &BackgroundExecutor) -> Option<StoppedRun> {
    if let Some(prev) = request.prev_stop {
        let _ = prev.wait(bg).await;
    }
    let (started_id, stop_already_sent) = match request.starting {
        Some(slot) => {
            slot.request_stop();
            slot.wait_done_bounded(bg).await;
            slot.started_run_info()
        }
        None => (None, false),
    };
    let session = request.session?;
    let run_id = request.live_run_id.or(started_id);
    let final_record = match run_id {
        Some(id) => stop_and_poll(&session, id, stop_already_sent, bg).await,
        None => None,
    };
    drop_session_bounded(session, bg).await;
    final_record
}

async fn stop_and_poll(
    session: &Arc<ActionSession>,
    run_id: String,
    stop_already_sent: bool,
    bg: &BackgroundExecutor,
) -> Option<StoppedRun> {
    let stop_failed = if stop_already_sent {
        false
    } else {
        let call = StopCall::spawn(Arc::clone(session), run_id.clone());
        call.wait_bounded(bg).await.is_err()
    };
    let attempts = if stop_failed {
        ERROR_STOP_WAIT_ATTEMPTS
    } else {
        STOP_WAIT_ATTEMPTS
    };
    let mut final_record = None;
    for _ in 0..attempts {
        let sess = Arc::clone(session);
        let id = run_id.clone();
        let Ok(outcome) = bg.spawn(async move { read_status_once(&sess, &id) }).await else {
            break;
        };
        let still_live = outcome.live;
        final_record = Some((outcome.record, outcome.follow_error));
        if !still_live {
            break;
        }
        bg.timer(STOP_POLL_INTERVAL).await;
    }
    let (record, follow_error) = final_record?;
    // Read after the final status, so the lines sent before the end are included.
    // A failed read leaves the log out; the record is still shown.
    let sess = Arc::clone(session);
    let log = bg
        .spawn(async move { read_log_once(&sess, &run_id, 0).ok() })
        .await;
    Some(StoppedRun {
        record,
        follow_error,
        log,
    })
}

/// Closes the controller's kept run host and drops its session on a dedicated OS thread.
/// Waits up to a bounded time without dropping `ActionSession` on the interface thread.
pub(crate) async fn drop_session_bounded(session: Arc<ActionSession>, bg: &BackgroundExecutor) {
    let done = Arc::new(AtomicBool::new(false));
    let worker_done = Arc::clone(&done);
    let spawned = thread::Builder::new()
        .name("session-drop".to_owned())
        .spawn(move || {
            session.close_kept_run_host();
            drop(session);
            worker_done.store(true, Ordering::Release);
        });
    if spawned.is_err() {
        return;
    }
    for _ in 0..DROP_WAIT_ATTEMPTS {
        if done.load(Ordering::Acquire) {
            return;
        }
        bg.timer(STOP_POLL_INTERVAL).await;
    }
}

/// Closes the session's kept run host, then drops `session`, on a dedicated OS thread without
/// waiting. The close comes first, so the host closes even when an agent or MCP handle still
/// holds the session's registry.
pub(crate) fn drop_session_detached(session: Arc<ActionSession>) {
    let _ = thread::Builder::new()
        .name("session-drop".to_owned())
        .spawn(move || {
            session.close_kept_run_host();
            drop(session);
        });
}

/// Releases a shared session copy off the interface thread without closing the controller's host.
pub(crate) fn drop_session_copy_detached(session: Arc<ActionSession>) {
    let _ = thread::Builder::new()
        .name("session-drop".to_owned())
        .spawn(move || drop(session));
}

pub(crate) fn run_start_blocking(
    session: &Arc<ActionSession>,
    rel: &str,
) -> Result<String, String> {
    match session.run_as_user("run.start", json!({ "path": rel })) {
        Ok(ActionOutput::RunStart { run_id }) => Ok(run_id),
        Ok(other) => Err(format!("Unexpected run start output: {other:?}")),
        Err(err) => Err(format!("Could not start run: {err}")),
    }
}

pub(crate) fn run_stop_blocking(session: &Arc<ActionSession>, run_id: &str) -> Result<(), String> {
    session
        .run_as_user("run.stop", json!({ "run_id": run_id }))
        .map(|_| ())
        .map_err(|err| format!("Could not stop run: {err}"))
}

fn lock_slot<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
#[path = "run_stop_wait_tests.rs"]
mod tests;
