//! Shared state of a run registry: run slots, live runs, follow threads, and
//! the guards that release them. Only `RunRegistry` values keep the owner
//! guard alive, so follow threads never stop their own registry.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError, Weak};
use std::thread::JoinHandle;

use super::RunRegistry;
use super::registry_host::RunControl;
use super::registry_summary::KeptSlot;
use crate::run_lock::RunLock;
use crate::run_store::RunStore;
use crate::runs::RunTracker;

/// Most runs that may be live or reserved at once.
pub(crate) const MAX_LIVE_RUNS: usize = 4;

/// Most ended runs whose messages are kept after they end. Older ones are
/// no longer held, so their messages are gone.
pub(crate) const MAX_KEPT_RUNS: usize = 8;

/// The tracker and host handle of one live run.
pub(crate) struct LiveRun {
    pub(crate) tracker: Arc<Mutex<RunTracker>>,
    pub(crate) control: Mutex<Option<Arc<dyn RunControl>>>,
    pub(crate) stop_requested: Mutex<bool>,
    /// The run's start number, from `RegistryInner::begin_run`.
    pub(crate) started: u64,
    /// The lock of the run folder, released when the run leaves its slot.
    pub(crate) folder_lock: Mutex<Option<RunLock>>,
}

/// Where the next host launch finds the engine. A live run keeps what it was started with.
#[derive(Clone)]
pub(crate) struct LaunchPaths {
    pub(crate) host_binary: Option<PathBuf>,
    pub(crate) engine_dir: Option<PathBuf>,
    /// The GMAT data folder of the install, given to every host launch.
    pub(crate) data_dir: Option<PathBuf>,
    /// Changes with every new set of paths, so a check can tell that they are still its own.
    pub(crate) number: u64,
}

impl LaunchPaths {
    pub(crate) fn new(
        host_binary: Option<PathBuf>,
        engine_dir: Option<PathBuf>,
        data_dir: Option<PathBuf>,
    ) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            host_binary,
            engine_dir,
            data_dir,
            number: NEXT.fetch_add(1, Ordering::Relaxed),
        }
    }
}

/// The engine setup a pre-run check used. A run it covers launches only with the same one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CheckedSetup {
    pub(crate) number: u64,
    pub(crate) plugins_off: Vec<String>,
}

/// State shared by a registry and its follow threads.
pub(crate) struct RegistryInner<L> {
    pub(crate) store: Arc<RunStore>,
    pub(crate) launcher: L,
    paths: Mutex<LaunchPaths>,
    slots: Mutex<usize>,
    pub(crate) live: Mutex<HashMap<String, Arc<LiveRun>>>,
    /// Trackers of the newest ended runs, oldest first, for their messages.
    pub(crate) kept: Mutex<VecDeque<(String, Arc<Mutex<RunTracker>>)>>,
    pub(crate) threads: Mutex<HashMap<String, JoinHandle<()>>>,
    pub(crate) follow_errors: Mutex<HashMap<String, String>>,
    /// The host of the newest finished run, open for command summaries.
    pub(crate) kept_host: Mutex<KeptSlot>,
}

impl<L> RegistryInner<L> {
    pub(crate) fn new(
        store: Arc<RunStore>,
        host_binary: Option<PathBuf>,
        engine_dir: Option<PathBuf>,
        data_dir: Option<PathBuf>,
        launcher: L,
    ) -> Self {
        Self {
            store,
            launcher,
            paths: Mutex::new(LaunchPaths::new(host_binary, engine_dir, data_dir)),
            slots: Mutex::new(0),
            live: Mutex::new(HashMap::new()),
            kept: Mutex::new(VecDeque::new()),
            threads: Mutex::new(HashMap::new()),
            follow_errors: Mutex::new(HashMap::new()),
            kept_host: Mutex::new(KeptSlot::default()),
        }
    }

    pub(crate) fn launch_paths(&self) -> LaunchPaths {
        lock(&self.paths).clone()
    }

    /// Takes one slot, or returns `None` when all are in use.
    pub(crate) fn reserve_slot(self: &Arc<Self>) -> Option<RunSlot<L>> {
        let mut slots = lock(&self.slots);
        if *slots >= MAX_LIVE_RUNS {
            return None;
        }
        *slots += 1;
        Some(RunSlot {
            inner: Arc::downgrade(self),
            consumed: false,
        })
    }

    pub(crate) fn release_slot(&self) {
        let mut slots = lock(&self.slots);
        *slots = slots.saturating_sub(1);
    }

    pub(crate) fn record_follow_error(&self, id: &str, error: String) {
        lock(&self.follow_errors).insert(id.to_string(), error);
    }

    /// Removes a live run and frees its slot. Does nothing for an unknown id,
    /// so a slot is never released twice. The run's messages are kept before
    /// it leaves the live map, so a reader never sees neither.
    pub(crate) fn finish(&self, id: &str) {
        let Some(live) = lock(&self.live).get(id).cloned() else {
            return;
        };
        self.keep_tracker(id, Arc::clone(&live.tracker));
        // Kept before the live entry goes, so a reader that sees the run not live finds its host.
        let control = lock(&live.control).clone();
        if let Some(control) = control {
            self.keep_host(id, live.started, control);
        }
        if lock(&self.live).remove(id).is_some() {
            // Before the slot is free, so a delete that sees the run ended finds no lock.
            drop(lock(&live.folder_lock).take());
            self.release_slot();
        }
    }

    /// Keeps an ended run's tracker for its messages, and drops the oldest
    /// kept run once more than `MAX_KEPT_RUNS` are held.
    fn keep_tracker(&self, id: &str, tracker: Arc<Mutex<RunTracker>>) {
        let mut kept = lock(&self.kept);
        kept.retain(|(kept_id, _)| kept_id != id);
        kept.push_back((id.to_string(), tracker));
        while kept.len() > MAX_KEPT_RUNS {
            kept.pop_front();
        }
    }

    /// Joins the follow threads that have already ended. Never waits on a
    /// running thread.
    pub(crate) fn join_finished_threads(&self) {
        let finished: Vec<JoinHandle<()>> = {
            let mut threads = lock(&self.threads);
            let ids: Vec<String> = threads
                .iter()
                .filter(|(_, handle)| handle.is_finished())
                .map(|(id, _)| id.clone())
                .collect();
            ids.iter().filter_map(|id| threads.remove(id)).collect()
        };
        for handle in finished {
            let _ = handle.join();
        }
    }
}

/// Held only by `RunRegistry` values. When the last one drops, every live run
/// is stopped and every follow thread is joined.
pub(crate) struct RegistryOwner<L> {
    pub(crate) inner: Arc<RegistryInner<L>>,
}

impl<L> Drop for RegistryOwner<L> {
    fn drop(&mut self) {
        let live_runs: Vec<Arc<LiveRun>> = lock(&self.inner.live).values().cloned().collect();
        for live in &live_runs {
            mark_drop_stop(live);
            stop_live_control(Some(live));
        }
        // Before the joins: a kept host holds its event sender, so a follow thread
        // still reading that channel would not end until the host is gone.
        self.inner.close_kept_host();
        let threads = std::mem::take(&mut *lock(&self.inner.threads));
        for (_, thread) in threads {
            let _ = thread.join();
        }
    }
}

impl<L> RunRegistry<L> {
    /// Where a run launched now would find the engine, read at once.
    pub(crate) fn launch_paths(&self) -> LaunchPaths {
        self.owner.inner.launch_paths()
    }

    /// Changes where later launches find the engine. Live runs and the messages of ended runs
    /// stay. The kept host of the last run is closed, because it runs the engine as it was.
    pub(crate) fn set_launch_paths(&self, paths: LaunchPaths) {
        let inner = &self.owner.inner;
        *lock(&inner.paths) = paths;
        inner.close_kept_host();
    }

    /// True while no run is live or reserved. Never waits: a delete that holds the slots
    /// counts as not idle.
    pub(crate) fn is_idle(&self) -> bool {
        match self.owner.inner.slots.try_lock() {
            Ok(slots) => *slots == 0,
            Err(TryLockError::Poisoned(slots)) => *slots.into_inner() == 0,
            Err(TryLockError::WouldBlock) => false,
        }
    }

    /// Runs `work` only while no run is live or reserved, and holds the slots so that none can
    /// start before it ends. The kept host of the last run is closed first, and the messages
    /// held for ended runs are dropped. `None` when a run is live or reserved.
    pub(crate) fn while_idle<T>(&self, work: impl FnOnce() -> T) -> Option<T> {
        let inner = &self.owner.inner;
        let slots = lock(&inner.slots);
        if *slots > 0 {
            return None;
        }
        inner.close_kept_host();
        lock(&inner.kept).clear();
        lock(&inner.follow_errors).clear();
        let result = work();
        drop(slots);
        Some(result)
    }
}

/// A reserved run slot. Dropping it before it is used releases the slot.
pub struct RunSlot<L> {
    inner: Weak<RegistryInner<L>>,
    consumed: bool,
}

impl<L> RunSlot<L> {
    /// True when this slot was reserved by `inner`.
    pub(crate) fn belongs_to(&self, inner: &Arc<RegistryInner<L>>) -> bool {
        std::ptr::eq(self.inner.as_ptr(), Arc::as_ptr(inner))
    }

    /// Marks the slot as used by a run. The run then owns the release.
    pub(crate) fn consume(&mut self) {
        self.consumed = true;
    }
}

impl<L> Drop for RunSlot<L> {
    fn drop(&mut self) {
        if self.consumed {
            return;
        }
        if let Some(inner) = self.inner.upgrade() {
            inner.release_slot();
        }
    }
}

/// Ends a live run when its follow thread exits, including by panic.
pub(crate) struct FollowExit<L> {
    inner: Weak<RegistryInner<L>>,
    id: String,
}

impl<L> FollowExit<L> {
    pub(crate) fn new(inner: Weak<RegistryInner<L>>, id: String) -> Self {
        Self { inner, id }
    }
}

impl<L> Drop for FollowExit<L> {
    fn drop(&mut self) {
        if let Some(inner) = self.inner.upgrade() {
            inner.finish(&self.id);
        }
    }
}

pub(crate) fn install_control(live: &LiveRun, control: Arc<dyn RunControl>) -> bool {
    *lock(&live.control) = Some(control);
    *lock(&live.stop_requested)
}

pub(crate) fn stop_live_control(live: Option<&LiveRun>) {
    let Some(live) = live else { return };
    let Some(control) = lock(&live.control).clone() else {
        return;
    };
    let _ = control.stop();
}

pub(crate) fn mark_drop_stop(live: &LiveRun) {
    lock(&live.tracker).request_stop();
    let no_control = lock(&live.control).is_none();
    if no_control {
        *lock(&live.stop_requested) = true;
    }
}

pub(crate) fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}
