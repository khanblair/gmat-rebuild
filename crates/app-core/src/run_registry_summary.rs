//! Keeps the host of the newest finished run open for command summaries, and asks it for them.
//!
//! Only one finished host is kept. Starting a run, closing the registry's kept host, or dropping
//! the registry closes it. The host is never started again here: a missing host is an error.

use std::sync::Arc;
use std::time::Duration;

use engine_client::{CommandSummaries, SummaryError};
use engine_protocol::CommandSummaryRequest;

use super::registry_host::RunControl;
use super::registry_state::{RegistryInner, lock};
use super::{RunLauncher, RunRegistry, RunRegistryError};

/// How long a finished run's host stays open with no summary request.
pub(crate) const KEPT_HOST_IDLE: Duration = Duration::from_secs(10 * 60);

/// Most time one summary request may take, from the write to the last part.
const SUMMARY_TIMEOUT: Duration = Duration::from_secs(60);

/// The host of the newest finished run, and the last answer asked of it.
pub(crate) struct KeptHost {
    pub(crate) run_id: String,
    pub(crate) control: Arc<dyn RunControl>,
    /// The answer for one coordinate system. Later pages are cut from it, with no new request.
    answer: Option<(String, CommandSummaries)>,
}

/// The kept host, and how many runs this registry has started.
#[derive(Default)]
pub(crate) struct KeptSlot {
    /// Runs started so far. A run keeps its host only while it is still the newest.
    pub(crate) starts: u64,
    host: Option<KeptHost>,
}

impl<L> RegistryInner<L> {
    /// Counts a new run and closes the kept host, under one lock. Returns the run's start number.
    pub(crate) fn begin_run(&self) -> u64 {
        let (started, closed) = {
            let mut slot = lock(&self.kept_host);
            slot.starts += 1;
            (slot.starts, slot.host.take())
        };
        drop(closed);
        started
    }

    /// Keeps the host of a finished run. When a newer run has started since, the host is not
    /// kept and closes when `control` drops, so an older host never stays open during a new run.
    pub(crate) fn keep_host(&self, run_id: &str, started: u64, control: Arc<dyn RunControl>) {
        let displaced = {
            let mut slot = lock(&self.kept_host);
            if slot.starts != started {
                return;
            }
            slot.host.replace(KeptHost {
                run_id: run_id.to_owned(),
                control,
                answer: None,
            })
        };
        drop(displaced);
    }

    /// Closes the kept host, if any. The host exits when its last handle drops.
    pub(crate) fn close_kept_host(&self) {
        let closed = lock(&self.kept_host).host.take();
        drop(closed);
    }

    /// The kept host, when it belongs to `run_id`.
    fn kept_control(&self, run_id: &str) -> Option<Arc<dyn RunControl>> {
        lock(&self.kept_host)
            .host
            .as_ref()
            .filter(|kept| kept.run_id == run_id)
            .map(|kept| Arc::clone(&kept.control))
    }

    /// The kept answer for `run_id` in `coordinate_system`, if one was asked.
    fn cached_answer(&self, run_id: &str, coordinate_system: &str) -> Option<CommandSummaries> {
        lock(&self.kept_host)
            .host
            .as_ref()
            .filter(|kept| kept.run_id == run_id)
            .and_then(|kept| kept.answer.as_ref())
            .filter(|(system, _)| system == coordinate_system)
            .map(|(_, answer)| answer.clone())
    }

    /// Keeps an answer for later pages. Stored only while `control` is still the kept host.
    fn store_answer(
        &self,
        run_id: &str,
        control: &Arc<dyn RunControl>,
        coordinate_system: &str,
        answer: &CommandSummaries,
    ) {
        if let Some(kept) = lock(&self.kept_host).host.as_mut()
            && kept.run_id == run_id
            && Arc::ptr_eq(&kept.control, control)
        {
            kept.answer = Some((coordinate_system.to_owned(), answer.clone()));
        }
    }

    /// Drops the kept host when it belongs to `run_id`. The engine client has already closed a
    /// host whose request failed, so the entry is only a stale handle.
    fn forget_kept_host(&self, run_id: &str) {
        let forgotten = {
            let mut slot = lock(&self.kept_host);
            if slot.host.as_ref().is_some_and(|kept| kept.run_id == run_id) {
                slot.host.take()
            } else {
                None
            }
        };
        drop(forgotten);
    }
}

impl<L> RunRegistry<L>
where
    L: RunLauncher + 'static,
{
    /// Closes the kept host, if any. Handles that still hold this registry cannot keep it open.
    pub fn close_kept_host(&self) {
        self.inner().close_kept_host();
    }

    /// The command summaries of a finished run, in mission order, from the host kept for it.
    ///
    /// The run must have ended and its host must still be kept. The first answer for a run and
    /// coordinate system is kept while the host is, so later pages need no new request. The lock
    /// is not held during a request. A host that fails a request is closed and reported as gone.
    pub fn command_summaries(
        &self,
        run_id: &str,
        coordinate_system: &str,
    ) -> Result<CommandSummaries, RunRegistryError> {
        if self.status(run_id)?.live {
            return Err(RunRegistryError::SummaryNotReady {
                id: run_id.to_owned(),
            });
        }
        let inner = self.inner();
        if let Some(answer) = inner.cached_answer(run_id, coordinate_system) {
            return Ok(answer);
        }
        let control =
            inner
                .kept_control(run_id)
                .ok_or_else(|| RunRegistryError::SummaryHostGone {
                    id: run_id.to_owned(),
                })?;
        let request = CommandSummaryRequest {
            coordinate_system: coordinate_system.to_owned(),
            command: None,
        };
        match control.command_summaries(&request, SUMMARY_TIMEOUT) {
            Ok(summaries) => {
                inner.store_answer(run_id, &control, coordinate_system, &summaries);
                Ok(summaries)
            }
            Err(source @ SummaryError::Refused { .. }) => Err(RunRegistryError::Summary {
                id: run_id.to_owned(),
                source,
            }),
            // Any other failure closes the host (see keep_alive.rs), so the run has no host now.
            Err(_) => {
                inner.forget_kept_host(run_id);
                Err(RunRegistryError::SummaryHostGone {
                    id: run_id.to_owned(),
                })
            }
        }
    }
}
