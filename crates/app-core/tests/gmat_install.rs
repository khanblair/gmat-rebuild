//! The GMAT install folder: the data folder given to every engine host launch, and the help
//! folder choice. Launches and checks use fakes, so no engine is needed.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app_core::actions::{ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT};
use app_core::audit::{AuditLog, RotationConfig};
use app_core::permissions::PermissionMode;
use app_core::run_check::{CleanChecker, RunChecker};
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use engine_client::{CheckError, LaunchConfig, RunEnd, RunEvent};
use engine_protocol::{CheckResultFrame, EndStatus};
use futures::SinkExt;
use futures::channel::mpsc::{self, Sender};
use serde_json::json;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A temporary folder tree, removed when the test ends.
struct Env {
    root: PathBuf,
}

impl Env {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("gmat-install-{label}-{}-{id}", std::process::id()));
        fs::create_dir_all(root.join("workspace")).expect("workspace");
        fs::write(
            root.join("workspace").join("m.script"),
            MINIMAL_MISSION_SCRIPT,
        )
        .expect("mission");
        Self { root }
    }

    fn workspace(&self) -> PathBuf {
        self.root.join("workspace")
    }

    fn audit(&self) -> Arc<AuditLog> {
        let path = self.root.join("audit.jsonl");
        Arc::new(AuditLog::open(path, RotationConfig::default()).expect("audit"))
    }

    /// A folder with a help page in `docs/help/html`, the layout of a GMAT install.
    fn help_folder(&self, name: &str, page: &str, text: &str) -> PathBuf {
        let folder = self.root.join(name);
        let html = folder.join("docs").join("help").join("html");
        fs::create_dir_all(&html).expect("help folder");
        fs::write(
            html.join(format!("{page}.html")),
            format!("<title>{page}</title><p>{text}</p>"),
        )
        .expect("help page");
        folder
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Holds the event sender. A stop sends `Ended`, so the follow thread can end.
struct Control {
    sender: Mutex<Option<Sender<RunEvent>>>,
}

impl RunControl for Control {
    fn start(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        let Some(mut sender) = self.sender.lock().unwrap().take() else {
            return Ok(());
        };
        futures::executor::block_on(sender.send(RunEvent::Ended(RunEnd {
            status: EndStatus::Stopped,
            engine_status: None,
            plot_points_dropped: 0,
            reason: Some("fake stop".to_string()),
        })))
        .map_err(|_| RunLaunchError::Message("fake receiver closed".to_string()))
    }
}

/// Records the data folder of each launch.
#[derive(Default)]
struct Launches(Mutex<Vec<Option<PathBuf>>>);

impl RunLauncher for Launches {
    fn launch(&self, config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        self.0.lock().unwrap().push(config.data_dir.clone());
        let (sender, receiver) = mpsc::channel(16);
        Ok(LaunchedRun {
            control: Box::new(Control {
                sender: Mutex::new(Some(sender)),
            }),
            events: receiver,
        })
    }
}

/// Records the data folder of each pre-run check, then answers as a clean check does.
#[derive(Default)]
struct Checks(Mutex<Vec<Option<PathBuf>>>);

impl RunChecker for Checks {
    fn check(
        &self,
        config: LaunchConfig,
        time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        self.0.lock().unwrap().push(config.data_dir.clone());
        CleanChecker.check(config, time_limit)
    }
}

/// Starts a run through the agent door and returns the data folders seen by the
/// pre-run check and by the launch. `install_first` picks the builder order.
fn start_run(
    env: &Env,
    install: Option<&Path>,
    install_first: bool,
) -> (Vec<Option<PathBuf>>, Vec<Option<PathBuf>>) {
    let launches = Arc::new(Launches::default());
    let checks = Arc::new(Checks::default());
    let base = ActionSession::new(env.workspace(), env.audit()).expect("session");
    let with_install = |session: ActionSession| match install {
        Some(folder) => session.with_gmat_install(folder),
        None => session,
    };
    let session = if install_first {
        with_install(base).with_engine_paths("host", "engine")
    } else {
        with_install(base.with_engine_paths("host", "engine"))
    }
    .with_run_checker(Arc::clone(&checks) as Arc<dyn RunChecker>)
    .with_run_launcher(Arc::clone(&launches) as Arc<dyn RunLauncher>);
    session.set_mode(PermissionMode::Auto).expect("mode");
    let outcome = session
        .agent_handle()
        .call("run.start", json!({ "path": "m.script" }))
        .expect("run.start");
    assert!(
        matches!(outcome, CallOutcome::Completed { .. }),
        "run did not start"
    );
    let checked = checks.0.lock().unwrap().clone();
    let launched = launches.0.lock().unwrap().clone();
    (checked, launched)
}

#[test]
fn a_run_gets_the_install_data_folder_only_when_there_is_an_install() {
    let env = Env::new("run");
    let install = env.root.join("GMAT");
    let (checked, launched) = start_run(&env, Some(&install), false);
    assert_eq!(launched, vec![Some(install.join("data"))]);
    assert_eq!(checked, vec![Some(install.join("data"))]);

    let (checked, launched) = start_run(&env, None, false);
    assert_eq!(launched, vec![None]);
    assert_eq!(checked, vec![None]);
}

#[test]
fn the_install_builder_order_does_not_matter() {
    let env = Env::new("order");
    let install = env.root.join("GMAT");
    let (checked, launched) = start_run(&env, Some(&install), true);
    assert_eq!(launched, vec![Some(install.join("data"))]);
    assert_eq!(checked, vec![Some(install.join("data"))]);
}

#[test]
fn help_comes_from_the_install_when_it_has_help_pages() {
    let env = Env::new("help-install");
    let install = env.help_folder("GMAT", "Achieve", "Targeter from the install.");
    let engine = env.help_folder("engine", "Other", "Targeter from the engine.");
    let session = ActionSession::new(env.workspace(), env.audit())
        .expect("session")
        .with_engine_paths("host", &engine)
        .with_gmat_install(&install);
    let library = session.help_library().expect("help library");
    let hits = library.search("targeter", 10).expect("search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].name, "Achieve");
}

#[test]
fn help_falls_back_to_the_engine_folder_without_install_help() {
    let env = Env::new("help-engine");
    let install = env.root.join("GMAT");
    fs::create_dir_all(&install).expect("install without docs");
    let engine = env.help_folder("engine", "Other", "Targeter from the engine.");
    let session = ActionSession::new(env.workspace(), env.audit())
        .expect("session")
        .with_engine_paths("host", &engine)
        .with_gmat_install(&install);
    let hits = session
        .help_library()
        .expect("help library")
        .search("targeter", 10)
        .expect("search");
    assert_eq!(hits[0].name, "Other");
}

#[test]
fn help_comes_from_the_install_without_engine_paths() {
    let env = Env::new("help-only");
    let install = env.help_folder("GMAT", "Achieve", "Targeter from the install.");
    let session = ActionSession::new(env.workspace(), env.audit())
        .expect("session")
        .with_gmat_install(&install);
    assert!(session.help_library().is_some());

    let bare = ActionSession::new(env.workspace(), env.audit()).expect("bare session");
    assert!(bare.help_library().is_none());
}
