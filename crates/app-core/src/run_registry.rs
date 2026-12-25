//! Live run ownership for one workspace.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

use engine_client::{LaunchConfig, RunEvent, SummaryError};
use futures::channel::mpsc::Receiver;
use thiserror::Error;

use crate::gmat_install::with_data_dir;
use crate::run_log::RunMessages;
use crate::run_plots::{PlotPointsRead, RunPlotList};
use crate::run_progress::RunProgress;
use crate::run_store::{OUTPUT_DIR, RunInspection, RunStore, RunStoreError, existing_dir, follow};
use crate::runs::{RunRecord, RunTracker};
use registry_summary::KEPT_HOST_IDLE;

#[path = "run_registry_host.rs"]
mod registry_host;
#[path = "run_registry_state.rs"]
mod registry_state;
#[path = "run_registry_summary.rs"]
mod registry_summary;
#[cfg(test)]
#[path = "run_registry_tests.rs"]
mod run_registry_tests;

pub use registry_host::{EngineRunLauncher, LaunchedRun, RunControl, RunLaunchError, RunLauncher};
pub(crate) use registry_state::LaunchPaths;
pub use registry_state::RunSlot;

use registry_state::{
    FollowExit, LiveRun, MAX_LIVE_RUNS, RegistryInner, RegistryOwner, install_control, lock,
    stop_live_control,
};

/// A run record and the registry's live-run view of it.
#[derive(Debug, Clone, PartialEq)]
pub struct RunStatus {
    pub record: RunRecord,
    pub live: bool,
    /// An error from the background event follower, if one occurred.
    pub follow_error: Option<String>,
}

/// Errors returned by the run registry.
#[derive(Debug, Error)]
pub enum RunRegistryError {
    #[error(transparent)]
    Store(#[from] RunStoreError),
    #[error("the registry already has {MAX_LIVE_RUNS} live or reserved runs")]
    SlotLimit,
    #[error("engine host and engine paths must be configured before starting a run")]
    MissingEnginePaths,
    #[error("the run slot was reserved by another registry")]
    ForeignSlot,
    #[error("run is not live: {id}")]
    NotLive { id: String },
    #[error("could not launch run {id}: {source}")]
    Launch {
        id: String,
        #[source]
        source: RunLaunchError,
    },
    #[error("could not save run {id} after a launch failure: {source}")]
    LaunchSave {
        id: String,
        #[source]
        source: RunStoreError,
    },
    #[error("could not stop run {id}: {source}")]
    Stop {
        id: String,
        #[source]
        source: RunLaunchError,
    },
    #[error("could not change run {id}: {source}")]
    Control {
        id: String,
        #[source]
        source: RunLaunchError,
    },
    #[error("run {id} is still running; ask for its command summary after it ends")]
    SummaryNotReady { id: String },
    #[error(
        "the command summary host of run {id} is closed (the app restarted, the idle time passed, or another run started). Run the mission again to get its summary."
    )]
    SummaryHostGone { id: String },
    #[error("could not read the command summary of run {id}: {source}")]
    Summary {
        id: String,
        #[source]
        source: SummaryError,
    },
}

/// Tracks and controls runs belonging to one workspace.
///
/// Clones share one registry. When the last clone drops, every live run is
/// stopped and its follow thread is joined.
pub struct RunRegistry<L = EngineRunLauncher> {
    owner: Arc<RegistryOwner<L>>,
}

impl<L> Clone for RunRegistry<L> {
    fn clone(&self) -> Self {
        Self {
            owner: Arc::clone(&self.owner),
        }
    }
}

impl RunRegistry<EngineRunLauncher> {
    /// Builds a registry using the real engine host launcher.
    pub fn new(
        store: Arc<RunStore>,
        host_binary: Option<PathBuf>,
        engine_dir: Option<PathBuf>,
    ) -> Self {
        Self::with_launcher(store, host_binary, engine_dir, None, EngineRunLauncher)
    }
}

impl<L> RunRegistry<L>
where
    L: RunLauncher + 'static,
{
    /// Builds a registry with an injected launcher. `data_dir` is the GMAT data folder of
    /// the user's install, passed to every host launch; None keeps the engine's own data.
    pub fn with_launcher(
        store: Arc<RunStore>,
        host_binary: Option<PathBuf>,
        engine_dir: Option<PathBuf>,
        data_dir: Option<PathBuf>,
        launcher: L,
    ) -> Self {
        let inner = Arc::new(RegistryInner::new(
            store,
            host_binary,
            engine_dir,
            data_dir,
            launcher,
        ));
        Self {
            owner: Arc::new(RegistryOwner { inner }),
        }
    }

    fn inner(&self) -> &Arc<RegistryInner<L>> {
        &self.owner.inner
    }

    /// Inspects a mission without reserving a slot or creating a run folder.
    pub fn inspect(&self, mission: &str) -> Result<RunInspection, RunRegistryError> {
        self.inner().store.inspect(mission).map_err(Into::into)
    }

    /// Reserves one of the four run slots.
    pub fn reserve(&self) -> Result<RunSlot<L>, RunRegistryError> {
        self.inner()
            .reserve_slot()
            .ok_or(RunRegistryError::SlotLimit)
    }

    /// Reserves a slot and starts a run.
    pub fn start(&self, inspection: RunInspection) -> Result<String, RunRegistryError> {
        let slot = self.reserve()?;
        self.start_reserved(slot, inspection)
    }

    /// Starts a run using a caller-owned reservation. A slot from another
    /// registry is refused. The slot is released on every error path.
    pub fn start_reserved(
        &self,
        mut slot: RunSlot<L>,
        inspection: RunInspection,
    ) -> Result<String, RunRegistryError> {
        let inner = self.inner();
        if !slot.belongs_to(inner) {
            return Err(RunRegistryError::ForeignSlot);
        }
        // Check the engine paths before any run folder is made.
        let paths = inner.launch_paths();
        let (Some(host_binary), Some(engine_dir)) = (paths.host_binary, paths.engine_dir) else {
            return Err(RunRegistryError::MissingEnginePaths);
        };
        slot.consume();
        inner.join_finished_threads();
        // Only one finished host is kept: a new run closes the previous one.
        let started = inner.begin_run();
        let prepared = match inner.store.create_from_inspection(&inspection) {
            Ok(prepared) => prepared,
            Err(error) => {
                inner.release_slot();
                return Err(error.into());
            }
        };
        let id = prepared.record.id.clone();
        let tracker = Arc::new(Mutex::new(RunTracker::new(
            prepared.record.clone(),
            prepared.facts.clone(),
        )));
        let live_run = Arc::new(LiveRun {
            tracker: Arc::clone(&tracker),
            control: Mutex::new(None),
            stop_requested: Mutex::new(false),
            started,
        });
        lock(&inner.live).insert(id.clone(), Arc::clone(&live_run));
        let engine = (host_binary, engine_dir, paths.data_dir);
        let (control, events) = self.launch_host(&id, &tracker, engine, prepared)?;
        let stop_now = install_control(&live_run, Arc::clone(&control));
        if stop_now && let Err(source) = control.stop() {
            inner.record_follow_error(&id, source.to_string());
        }
        self.follow_in_thread(id.clone(), tracker, events)?;
        Ok(id)
    }

    fn launch_host(
        &self,
        id: &str,
        tracker: &Arc<Mutex<RunTracker>>,
        paths: (PathBuf, PathBuf, Option<PathBuf>),
        prepared: crate::run_store::PreparedRun,
    ) -> Result<(Arc<dyn RunControl>, Receiver<RunEvent>), RunRegistryError> {
        let (host_binary, engine_dir, data_dir) = paths;
        let mut config = LaunchConfig::new(
            host_binary,
            engine_dir,
            prepared.mission_path,
            prepared.output_dir,
            true,
        )
        .with_keep_alive_after_end(KEPT_HOST_IDLE);
        // The host leaves out exactly the plugins the record names.
        config.plugins_off = prepared.record.plugins_off.clone();
        let config = with_data_dir(config, data_dir.as_deref());
        let launched = match self.inner().launcher.launch(config) {
            Ok(launched) => launched,
            Err(source) => {
                self.fail_launch(id, tracker, source.clone())?;
                return Err(RunRegistryError::Launch {
                    id: id.to_string(),
                    source,
                });
            }
        };
        let control: Arc<dyn RunControl> = Arc::from(launched.control);
        if let Err(source) = control.start() {
            let _ = control.stop();
            self.fail_launch(id, tracker, source.clone())?;
            return Err(RunRegistryError::Launch {
                id: id.to_string(),
                source,
            });
        }
        Ok((control, launched.events))
    }

    fn follow_in_thread(
        &self,
        id: String,
        tracker: Arc<Mutex<RunTracker>>,
        events: Receiver<RunEvent>,
    ) -> Result<(), RunRegistryError> {
        let inner = self.inner();
        let weak = Arc::downgrade(inner);
        let follow_store = Arc::clone(&inner.store);
        let follow_id = id.clone();
        let follow_tracker = Arc::clone(&tracker);
        let thread = thread::Builder::new()
            .name(format!("run-follow-{id}"))
            .spawn(move || {
                // Runs on every exit, including a panic in `follow`.
                let _exit = FollowExit::new(weak.clone(), follow_id.clone());
                if let Err(error) = follow(events, &follow_tracker, &follow_store)
                    && let Some(inner) = weak.upgrade()
                {
                    inner.record_follow_error(&follow_id, error.to_string());
                }
            })
            .map_err(|source| RunLaunchError::Message(source.to_string()));
        let thread = match thread {
            Ok(thread) => thread,
            Err(source) => {
                let live = lock(&inner.live).get(&id).cloned();
                stop_live_control(live.as_deref());
                self.fail_launch(&id, &tracker, source.clone())?;
                return Err(RunRegistryError::Launch { id, source });
            }
        };
        lock(&inner.threads).insert(id, thread);
        Ok(())
    }

    /// Returns the record and whether the registry currently owns a live run.
    /// The live map is read first. A live run answers from its tracker. Any
    /// other run answers from the store, which the follower saves before it
    /// removes the live entry.
    pub fn status(&self, id: &str) -> Result<RunStatus, RunRegistryError> {
        let inner = self.inner();
        let follow_error = lock(&inner.follow_errors).get(id).cloned();
        let live = lock(&inner.live).get(id).cloned();
        if let Some(live) = live {
            let record = lock(&live.tracker).snapshot();
            return Ok(RunStatus {
                record,
                live: true,
                follow_error,
            });
        }
        let record = inner.store.load(id)?;
        Ok(RunStatus {
            record,
            live: false,
            follow_error,
        })
    }

    /// The engine messages of a run after sequence `after_seq` (0 for all kept).
    /// A live run, or one of the newest `MAX_KEPT_RUNS` ended runs, answers with
    /// its kept messages. An older run is still a run, so it answers with no
    /// messages. An unknown id is an error.
    pub fn run_messages(&self, id: &str, after_seq: u64) -> Result<RunMessages, RunRegistryError> {
        let inner = self.inner();
        let live = lock(&inner.live)
            .get(id)
            .map(|live| Arc::clone(&live.tracker));
        let tracker = live.or_else(|| {
            lock(&inner.kept)
                .iter()
                .find(|(kept_id, _)| kept_id == id)
                .map(|(_, tracker)| Arc::clone(tracker))
        });
        match tracker {
            Some(tracker) => Ok(lock(&tracker).messages(after_seq)),
            None => {
                inner.store.load(id)?;
                Ok(RunMessages::default())
            }
        }
    }

    /// The plots of a run. A run that is not held (see `run_messages`) has no
    /// plots here. An unknown id is an error.
    pub fn run_plots(&self, id: &str) -> Result<RunPlotList, RunRegistryError> {
        match self.held_tracker(id)? {
            Some(tracker) => Ok(lock(&tracker).plots()),
            None => Ok(RunPlotList::default()),
        }
    }

    /// One plot's points after point number `after_point` (0 for all kept).
    /// `None` when the run has no plot with `plot_id`, or is not held.
    pub fn run_plot_points(
        &self,
        id: &str,
        plot_id: u64,
        after_point: u64,
    ) -> Result<Option<PlotPointsRead>, RunRegistryError> {
        match self.held_tracker(id)? {
            Some(tracker) => Ok(lock(&tracker).plot_points_after(plot_id, after_point)),
            None => Ok(None),
        }
    }

    /// The bounded solver progress of a live or recently kept run. Older runs
    /// answer from their saved record, which also preserves progress for the
    /// agent after the live tracker is released.
    pub fn run_progress(&self, id: &str) -> Result<RunProgress, RunRegistryError> {
        match self.held_tracker(id)? {
            Some(tracker) => Ok(lock(&tracker).progress()),
            None => Ok(self.inner().store.load(id)?.solver_progress),
        }
    }

    /// The tracker of a live run or one of the newest kept ended runs. `None`
    /// for an older run, which is still a run. An unknown id is an error.
    fn held_tracker(&self, id: &str) -> Result<Option<Arc<Mutex<RunTracker>>>, RunRegistryError> {
        let inner = self.inner();
        let live = lock(&inner.live)
            .get(id)
            .map(|live| Arc::clone(&live.tracker));
        let tracker = live.or_else(|| {
            lock(&inner.kept)
                .iter()
                .find(|(kept_id, _)| kept_id == id)
                .map(|(_, tracker)| Arc::clone(tracker))
        });
        if tracker.is_none() {
            inner.store.load(id)?;
        }
        Ok(tracker)
    }

    /// Lists the newest runs, at most `limit`, each with its status. The flag is
    /// true when more runs exist. A run whose record cannot be read is skipped.
    pub(crate) fn list_runs(
        &self,
        limit: usize,
    ) -> Result<(Vec<RunStatus>, bool), RunRegistryError> {
        let mut records = self.inner().store.list()?;
        let truncated = records.len() > limit;
        records.truncate(limit);
        let statuses = records
            .iter()
            .filter_map(|record| self.status(&record.id).ok())
            .collect();
        Ok((statuses, truncated))
    }

    /// The output folder of a run, or `None` when the run has none. The folders
    /// on the way are checked, and a link is refused.
    pub(crate) fn output_dir(&self, id: &str) -> Result<Option<PathBuf>, RunRegistryError> {
        let output = self.inner().store.run_dir(id)?.join(OUTPUT_DIR);
        Ok(existing_dir(&output)?.then_some(output))
    }

    /// Records a stop request, then calls the host outside registry locks.
    /// The record is not saved here: the follower saves state changes.
    pub fn stop(&self, id: &str) -> Result<(), RunRegistryError> {
        let inner = self.inner();
        let live = lock(&inner.live)
            .get(id)
            .cloned()
            .ok_or_else(|| RunRegistryError::NotLive { id: id.to_string() })?;
        lock(&live.tracker).request_stop();
        let control = {
            let control = lock(&live.control);
            if control.is_none() {
                *lock(&live.stop_requested) = true;
            }
            control.clone()
        };
        if let Some(control) = control {
            control.stop().map_err(|source| RunRegistryError::Stop {
                id: id.to_string(),
                source,
            })?;
        }
        Ok(())
    }

    /// Asks the host of a live run to pause. The host applies it at its next plot frame or check.
    pub fn pause(&self, id: &str) -> Result<(), RunRegistryError> {
        self.host_control(id, |control| control.pause())
    }

    /// Asks the host of a paused run to resume.
    pub fn resume(&self, id: &str) -> Result<(), RunRegistryError> {
        self.host_control(id, |control| control.resume())
    }

    /// Sends one host control to a live run, outside the registry locks. A run whose host
    /// is not up yet has no control to send to, so it is not live for this purpose.
    fn host_control(
        &self,
        id: &str,
        send: impl FnOnce(&dyn RunControl) -> Result<(), RunLaunchError>,
    ) -> Result<(), RunRegistryError> {
        let inner = self.inner();
        let live = lock(&inner.live)
            .get(id)
            .cloned()
            .ok_or_else(|| RunRegistryError::NotLive { id: id.to_string() })?;
        let control = lock(&live.control)
            .clone()
            .ok_or_else(|| RunRegistryError::NotLive { id: id.to_string() })?;
        send(control.as_ref()).map_err(|source| RunRegistryError::Control {
            id: id.to_string(),
            source,
        })
    }

    fn fail_launch(
        &self,
        id: &str,
        tracker: &Arc<Mutex<RunTracker>>,
        error: RunLaunchError,
    ) -> Result<(), RunRegistryError> {
        let mut tracker = lock(tracker);
        tracker.apply(&RunEvent::Ended(engine_client::RunEnd {
            status: engine_protocol::EndStatus::RunError,
            engine_status: None,
            plot_points_dropped: 0,
            reason: Some(error.to_string()),
        }));
        let save = self.inner().store.save(&tracker.snapshot());
        drop(tracker);
        self.inner().finish(id);
        save.map_err(|source| RunRegistryError::LaunchSave {
            id: id.to_string(),
            source,
        })
    }
}
