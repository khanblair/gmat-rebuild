//! Starting a run: the checks before a run folder is made, and the host launch.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use engine_client::LaunchConfig;
use engine_client::RunEvent;
use futures::channel::mpsc::Receiver;

use super::registry_host::{RunControl, RunLauncher};
use super::registry_state::{CheckedSetup, LiveRun, RunSlot, install_control, lock};
use super::registry_summary::KEPT_HOST_IDLE;
use super::{RunRegistry, RunRegistryError};
use crate::gmat_install::with_data_dir;
use crate::run_store::{PreparedRun, RunInspection};
use crate::runs::RunTracker;

impl<L> RunRegistry<L>
where
    L: RunLauncher + 'static,
{
    /// Starts a run using a caller-owned reservation. A slot from another
    /// registry is refused. The slot is released on every error path.
    pub fn start_reserved(
        &self,
        slot: RunSlot<L>,
        inspection: RunInspection,
    ) -> Result<String, RunRegistryError> {
        self.start_checked(slot, inspection, None)
    }

    /// As `start_reserved`, for a run a pre-run check covers. It is refused, and no folder is
    /// made, when the engine or the turned-off plugins are no longer the ones checked.
    pub(crate) fn start_checked(
        &self,
        mut slot: RunSlot<L>,
        inspection: RunInspection,
        checked: Option<&CheckedSetup>,
    ) -> Result<String, RunRegistryError> {
        let inner = self.inner();
        if !slot.belongs_to(inner) {
            return Err(RunRegistryError::ForeignSlot);
        }
        // Check the engine paths before any run folder is made.
        let paths = inner.launch_paths();
        let plugins_off = engine_client::plugins_off();
        let (Some(host_binary), Some(engine_dir)) = (paths.host_binary, paths.engine_dir) else {
            return Err(RunRegistryError::MissingEnginePaths);
        };
        // What launches below is what is compared here, so a later switch changes nothing.
        if checked.is_some_and(|checked| {
            checked.number != paths.number || checked.plugins_off != plugins_off
        }) {
            return Err(RunRegistryError::SetupChanged);
        }
        slot.consume();
        inner.join_finished_threads();
        // Only one finished host is kept: a new run closes the previous one.
        let started = inner.begin_run();
        let mut prepared = match inner.store.create_with_plugins(&inspection, plugins_off) {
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
            folder_lock: Mutex::new(prepared.lock.take()),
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
        prepared: PreparedRun,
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
}
