//! Keeps a run host and its socket open after `end`, so command summaries can be asked through the same
//! `RunHost`. Off by default: the launch config opts in with a bounded idle time.
//!
//! While kept open, the run reader routes `summary` parts and the summary `end` to the one
//! request in flight. Nothing else is read as run output. The socket closes on `stop`, on drop,
//! or after the idle time with no request, and the host is reaped in each case.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use engine_protocol::{CommandSummaryRequest, HostFrame, ProtocolError, encode_summary_request};

use crate::host::RunHost;
use crate::summary::{Collector, CommandSummaries, SummaryError, write_failed};
use crate::supervisor::{Supervisor, lock_unpoisoned};

/// How often the idle watcher checks the clock.
const IDLE_POLL: Duration = Duration::from_millis(50);

/// Shared between the run reader and the `RunHost` handle.
pub(crate) struct SummaryChannel {
    idle: Option<Duration>,
    /// The sender for the one summary request in flight, if any.
    slot: Mutex<Option<Sender<HostFrame>>>,
    last_used: Mutex<Instant>,
    kept_open: AtomicBool,
}

impl SummaryChannel {
    pub(crate) fn new(idle: Option<Duration>) -> Arc<Self> {
        Arc::new(Self {
            idle,
            slot: Mutex::new(None),
            last_used: Mutex::new(Instant::now()),
            kept_open: AtomicBool::new(false),
        })
    }

    /// True when the launch config asked to keep the host open after `end`.
    pub(crate) const fn enabled(&self) -> bool {
        self.idle.is_some()
    }

    pub(crate) fn is_kept_open(&self) -> bool {
        self.kept_open.load(Ordering::SeqCst)
    }

    pub(crate) fn touch(&self) {
        *lock_unpoisoned(&self.last_used) = Instant::now();
    }

    /// Hands a summary part to the waiting request. Returns false for a summary `end` that
    /// nobody is waiting for, which is a protocol violation. Other summary parts are ignored
    /// when nothing is waiting.
    pub(crate) fn route(&self, frame: HostFrame) -> bool {
        let is_end = matches!(frame, HostFrame::End(_));
        match lock_unpoisoned(&self.slot).as_ref() {
            Some(sender) => {
                let _ = sender.send(frame);
                true
            }
            None => !is_end,
        }
    }

    /// Called when `end` has been read. Starts the idle watcher; the socket stays open.
    pub(crate) fn keep_open(self: &Arc<Self>, supervisor: &Arc<Supervisor>) {
        {
            let _slot = lock_unpoisoned(&self.slot);
            self.kept_open.store(true, Ordering::SeqCst);
        }
        self.touch();
        let idle = self.idle.unwrap_or(Duration::ZERO);
        let watched = Arc::clone(self);
        let sup = Arc::clone(supervisor);
        let spawned = thread::Builder::new()
            .name("engine-host-idle".to_owned())
            .spawn(move || watched.watch_idle(&sup, idle));
        if spawned.is_err() {
            self.close(supervisor);
        }
    }

    fn watch_idle(&self, supervisor: &Arc<Supervisor>, idle: Duration) {
        loop {
            thread::sleep(IDLE_POLL);
            if self.close_if_idle(supervisor, idle) {
                return;
            }
        }
    }

    /// Closes the kept socket if no request is in flight and the idle time has passed. The check
    /// and the close happen under the slot lock, which `command_summaries` also holds while it
    /// starts a request. So a request either starts first and keeps the socket, or is refused
    /// after the close. Returns true when the watcher should stop.
    fn close_if_idle(&self, supervisor: &Arc<Supervisor>, idle: Duration) -> bool {
        let mut slot = lock_unpoisoned(&self.slot);
        if !self.is_kept_open() {
            return true;
        }
        if slot.is_some() || lock_unpoisoned(&self.last_used).elapsed() < idle {
            return false;
        }
        let retired = self.retire_locked(&mut slot);
        drop(slot);
        if retired {
            release(supervisor);
        }
        true
    }

    /// Marks the socket closed and drops any waiting request's sender, so that request fails at
    /// once instead of waiting out its timeout. Must be called with the slot lock held.
    /// Returns true for the one caller that actually closed it.
    fn retire_locked(&self, slot: &mut Option<Sender<HostFrame>>) -> bool {
        *slot = None;
        self.kept_open.swap(false, Ordering::SeqCst)
    }

    /// Closes the kept socket once. The host exits on socket close and is reaped in the background.
    pub(crate) fn close(&self, supervisor: &Arc<Supervisor>) {
        let retired = {
            let mut slot = lock_unpoisoned(&self.slot);
            self.retire_locked(&mut slot)
        };
        if retired {
            release(supervisor);
        }
    }
}

/// Closes the socket and reaps the host in the background.
fn release(supervisor: &Arc<Supervisor>) {
    supervisor.close_connection();
    Supervisor::spawn_graceful_reaper(supervisor);
}

impl RunHost {
    /// Asks the host that finished a run for its command summaries.
    ///
    /// Needs `LaunchConfig::with_keep_alive_after_end` and a run that has sent `end`. The host
    /// is not run again. `timeout` covers the whole request.
    ///
    /// Only `Ok` and a `Refused` answer (the host's own error part) leave the host open. Any
    /// other outcome closes and kills it, because the host may still have frames for this
    /// request on the wire, and the next request would read them.
    pub fn command_summaries(
        &self,
        request: &CommandSummaryRequest,
        timeout: Duration,
    ) -> Result<CommandSummaries, SummaryError> {
        let _one_at_a_time = lock_unpoisoned(&self.summary_gate);
        let (sender, answers) = mpsc::channel();
        {
            // The kept check and the install happen under the slot lock, the same lock the idle
            // watcher and `close` hold, so the socket cannot close between the two.
            let mut slot = lock_unpoisoned(&self.summaries.slot);
            if !self.summaries.is_kept_open() {
                return Err(SummaryError::HostFailed {
                    reason: "the run host is not kept open after end; enable keep-alive on the launch config and ask after end"
                        .to_owned(),
                });
            }
            *slot = Some(sender);
            self.summaries.touch();
        }
        let outcome = exchange(&self.supervisor, request, &answers, timeout);
        *lock_unpoisoned(&self.summaries.slot) = None;
        self.summaries.touch();
        match &outcome {
            Ok(_) | Err(SummaryError::Refused { .. }) => {}
            Err(_) => {
                self.summaries.close(&self.supervisor);
                self.supervisor.kill_and_reap_child();
            }
        }
        outcome
    }
}

fn exchange(
    supervisor: &Supervisor,
    request: &CommandSummaryRequest,
    answers: &Receiver<HostFrame>,
    timeout: Duration,
) -> Result<CommandSummaries, SummaryError> {
    let deadline = Instant::now() + timeout;
    let bytes =
        encode_summary_request(request).map_err(|err: ProtocolError| SummaryError::HostFailed {
            reason: err.to_string(),
        })?;
    {
        let mut guard = lock_unpoisoned(&supervisor.writer);
        let Some(writer) = guard.as_mut() else {
            return Err(SummaryError::HostFailed {
                reason: "the connection to the run host is closed".to_owned(),
            });
        };
        writer
            .write_all(&bytes)
            .and_then(|()| writer.flush())
            .map_err(|err| write_failed(err, timeout))?;
    }
    let mut collector = Collector::new(request);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(SummaryError::TimedOut { limit: timeout });
        }
        match answers.recv_timeout(remaining) {
            Ok(frame) => {
                if let Some(outcome) = collector.push(frame) {
                    return outcome;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                return Err(SummaryError::TimedOut { limit: timeout });
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err(SummaryError::HostFailed {
                    reason: "the run host closed the connection before the answer".to_owned(),
                });
            }
        }
    }
}
