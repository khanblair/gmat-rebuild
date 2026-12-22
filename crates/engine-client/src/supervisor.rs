//! Shared process supervision, graceful reaping and stop watchdog.

use std::io;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, ExitStatus};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use engine_protocol::ProtocolError;

use crate::error::ClientError;

const EXIT_STATUS_WAIT_WINDOW: Duration = Duration::from_millis(250);
const EXIT_POLL_INTERVAL: Duration = Duration::from_millis(5);
const REAP_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Kills and reaps a spawned child if supervision setup fails before handoff.
pub(crate) struct ChildGuard(Option<Child>);

impl ChildGuard {
    pub(crate) const fn new(child: Option<Child>) -> Self {
        Self(child)
    }

    pub(crate) fn pid(&self) -> Option<u32> {
        self.0.as_ref().map(Child::id)
    }

    pub(crate) fn take(&mut self) -> Option<Child> {
        self.0.take()
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub(crate) struct SharedState {
    pub(crate) ended: bool,
    pub(crate) dropped: bool,
    pub(crate) forced_kill_reason: Option<String>,
    pub(crate) exit_status: Option<ExitStatus>,
    pub(crate) watchdog_started: bool,
    pub(crate) reaper_started: bool,
}

pub(crate) struct Supervisor {
    pub(crate) state: Mutex<SharedState>,
    pub(crate) state_changed: Condvar,
    pub(crate) child: Mutex<Option<Child>>,
    pub(crate) writer: Mutex<Option<UnixStream>>,
    pub(crate) stop_timeout: Duration,
    pub(crate) exit_grace_period: Duration,
}

impl Supervisor {
    pub(crate) fn new(
        child: Option<Child>,
        writer: UnixStream,
        stop_timeout: Duration,
        exit_grace_period: Duration,
    ) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(SharedState {
                ended: false,
                dropped: false,
                forced_kill_reason: None,
                exit_status: None,
                watchdog_started: false,
                reaper_started: false,
            }),
            state_changed: Condvar::new(),
            child: Mutex::new(child),
            writer: Mutex::new(Some(writer)),
            stop_timeout,
            exit_grace_period,
        })
    }

    pub(crate) fn is_ended(&self) -> bool {
        lock_unpoisoned(&self.state).ended
    }

    pub(crate) fn is_dropped(&self) -> bool {
        lock_unpoisoned(&self.state).dropped
    }

    pub(crate) fn mark_ended(&self) {
        let mut state = lock_unpoisoned(&self.state);
        state.ended = true;
        self.state_changed.notify_all();
    }

    pub(crate) fn mark_dropped(&self) {
        let mut state = lock_unpoisoned(&self.state);
        state.dropped = true;
        self.state_changed.notify_all();
    }

    pub(crate) fn close_connection(&self) {
        if let Some(stream) = lock_unpoisoned(&self.writer).take() {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    pub(crate) fn child_has_exited(&self) -> bool {
        self.try_reap_child().is_some()
    }

    pub(crate) fn has_child(&self) -> bool {
        lock_unpoisoned(&self.child).is_some()
    }

    pub(crate) fn try_reap_child(&self) -> Option<ExitStatus> {
        if let Some(status) = lock_unpoisoned(&self.state).exit_status {
            return Some(status);
        }
        let mut guard = lock_unpoisoned(&self.child);
        let child = guard.as_mut()?;
        match child.try_wait() {
            Ok(Some(status)) => {
                let _ = guard.take();
                drop(guard);
                lock_unpoisoned(&self.state).exit_status = Some(status);
                Some(status)
            }
            Ok(None) | Err(_) => None,
        }
    }

    pub(crate) fn wait_briefly_for_exit(&self) -> Option<ExitStatus> {
        if let Some(status) = self.try_reap_child() {
            return Some(status);
        }
        if !self.has_child() {
            return None;
        }
        let deadline = Instant::now() + EXIT_STATUS_WAIT_WINDOW;
        loop {
            if let Some(status) = self.try_reap_child() {
                return Some(status);
            }
            let remaining = deadline.checked_duration_since(Instant::now())?;
            if remaining.is_zero() {
                return None;
            }
            thread::sleep(remaining.min(EXIT_POLL_INTERVAL));
        }
    }

    pub(crate) fn kill_and_reap_child(&self) {
        let mut guard = lock_unpoisoned(&self.child);
        let Some(mut child) = guard.take() else {
            return;
        };
        drop(guard);
        let _ = child.kill();
        if let Ok(status) = child.wait() {
            lock_unpoisoned(&self.state).exit_status = Some(status);
        }
    }

    pub(crate) fn start_stop_watchdog(supervisor: &Arc<Self>) {
        {
            let mut state = lock_unpoisoned(&supervisor.state);
            if state.ended || state.dropped || state.watchdog_started {
                return;
            }
            state.watchdog_started = true;
        }
        let sup = Arc::clone(supervisor);
        let _ = thread::Builder::new()
            .name("engine-host-watchdog".to_owned())
            .spawn(move || run_stop_watchdog(&sup));
    }

    pub(crate) fn spawn_graceful_reaper(supervisor: &Arc<Self>) {
        if !supervisor.has_child() {
            return;
        }
        {
            let mut state = lock_unpoisoned(&supervisor.state);
            if state.reaper_started {
                return;
            }
            state.reaper_started = true;
        }
        let sup = Arc::clone(supervisor);
        let spawned = thread::Builder::new()
            .name("engine-host-reaper".to_owned())
            .spawn(move || reap_after_grace(&sup));
        if spawned.is_err() {
            supervisor.kill_and_reap_child();
        }
    }

    pub(crate) fn disconnect_reason(&self, fallback: &str) -> String {
        {
            let state = lock_unpoisoned(&self.state);
            if let Some(reason) = state.forced_kill_reason.clone() {
                drop(state);
                let _ = self.wait_briefly_for_exit();
                return reason;
            }
            if state.dropped {
                return "run host handle was dropped before sending end".to_owned();
            }
        }
        if let Some(status) = self.wait_briefly_for_exit() {
            return format_exit_reason(status);
        }
        fallback.to_owned()
    }

    fn kill_child_for_stop_timeout(&self) {
        {
            let mut state = lock_unpoisoned(&self.state);
            if state.ended || state.dropped {
                return;
            }
            state.forced_kill_reason = Some("host did not send end before stop timeout".to_owned());
        }
        // Only kill the child; do not shut down the socket, so any unread end
        // frame queued behind a full event channel can still be delivered.
        let mut guard = lock_unpoisoned(&self.child);
        if let Some(child) = guard.as_mut() {
            let _ = child.kill();
        }
    }
}

fn run_stop_watchdog(supervisor: &Supervisor) {
    let state = lock_unpoisoned(&supervisor.state);
    let (state, wait_result) = supervisor
        .state_changed
        .wait_timeout_while(state, supervisor.stop_timeout, |s| !s.ended && !s.dropped)
        .unwrap_or_else(PoisonError::into_inner);
    let should_kill = wait_result.timed_out() && !state.ended && !state.dropped;
    drop(state);
    if should_kill {
        supervisor.kill_child_for_stop_timeout();
    }
}

fn reap_after_grace(supervisor: &Supervisor) {
    let deadline = Instant::now() + supervisor.exit_grace_period;
    loop {
        if supervisor.try_reap_child().is_some() || !supervisor.has_child() {
            return;
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        if remaining.is_zero() {
            break;
        }
        thread::sleep(remaining.min(REAP_POLL_INTERVAL));
    }
    supervisor.kill_and_reap_child();
}

fn format_exit_reason(status: ExitStatus) -> String {
    if let Some(code) = status.code() {
        return format!("host exited with status {code} before sending end");
    }
    if let Some(signal) = status.signal() {
        return format!("host was terminated by signal {signal} before sending end");
    }
    "host exited before sending end".to_owned()
}

pub(crate) fn map_send_error(err: ProtocolError, host_ended: bool) -> ClientError {
    match err {
        ProtocolError::Io(io_err)
            if host_ended
                || matches!(
                    io_err.kind(),
                    io::ErrorKind::BrokenPipe
                        | io::ErrorKind::ConnectionReset
                        | io::ErrorKind::NotConnected
                ) =>
        {
            ClientError::HostEnded
        }
        ProtocolError::Io(io_err) => ClientError::SendFailed(io_err),
        other => ClientError::Protocol(other),
    }
}

pub(crate) fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
