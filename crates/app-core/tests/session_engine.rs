//! Changing the engine of an open session, and the plugins a run record names. These tests set
//! the process-wide list of turned-off plugins, so they have their own test binary.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use app_core::actions::{ActionOutput, ActionSession, MINIMAL_MISSION_SCRIPT};
use app_core::audit::{Actor, AuditLog, RotationConfig};
use app_core::permissions::PermissionMode;
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use app_core::runs::RunRecord;
use app_core::set_plugins_off;
use engine_client::{LaunchConfig, RunEnd, RunEvent};
use engine_protocol::EndStatus;
use futures::SinkExt;
use futures::channel::mpsc;
use serde_json::json;

/// The tests change one process-wide list, so they take turns.
static PLUGIN_LIST: Mutex<()> = Mutex::new(());

fn plugin_list() -> MutexGuard<'static, ()> {
    PLUGIN_LIST.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ends each run at once and keeps the launch configurations.
#[derive(Default, Clone)]
struct Recorder(Arc<Mutex<Vec<LaunchConfig>>>);

struct Done;

impl RunControl for Done {
    fn start(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        Ok(())
    }
}

impl RunLauncher for Recorder {
    fn launch(&self, config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        self.0.lock().expect("configs").push(config);
        let (mut sender, receiver) = mpsc::channel(4);
        futures::executor::block_on(sender.send(RunEvent::Ended(RunEnd {
            status: EndStatus::Stopped,
            engine_status: None,
            plot_points_dropped: 0,
            reason: None,
        })))
        .expect("send end");
        Ok(LaunchedRun {
            control: Box::new(Done),
            events: receiver,
        })
    }
}

struct Env {
    root: PathBuf,
    launcher: Recorder,
    session: ActionSession,
}

impl Env {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "gmat-rebuild-session-engine-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("workspace");
        fs::write(workspace.join("m.script"), MINIMAL_MISSION_SCRIPT).expect("mission");
        let audit = AuditLog::open(root.join("audit.jsonl"), RotationConfig::default());
        let launcher = Recorder::default();
        let session = ActionSession::new(&workspace, Arc::new(audit.expect("audit")))
            .expect("session")
            .with_engine_paths("old-host", "old-engine")
            .with_run_checker(Arc::new(app_core::run_check::CleanChecker))
            .with_run_launcher(Arc::new(launcher.clone()));
        Self {
            root,
            launcher,
            session,
        }
    }

    fn run(&self) -> String {
        let started = self
            .session
            .run_as_user("run.start", json!({ "path": "m.script" }))
            .expect("start");
        match started {
            ActionOutput::RunStart { run_id } => run_id,
            other => panic!("expected a run start, got {other:?}"),
        }
    }

    fn record(&self, run_id: &str) -> RunRecord {
        let path = self
            .root
            .join("workspace/.gmat-rebuild/runs")
            .join(run_id)
            .join("record.json");
        serde_json::from_str(&fs::read_to_string(path).expect("record")).expect("record reads")
    }

    fn last_launch(&self) -> LaunchConfig {
        let configs = self.launcher.0.lock().expect("configs");
        configs.last().expect("a launch").clone()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_new_engine_reaches_the_handles_and_keeps_the_choices_and_the_undo_history() {
    let _list = plugin_list();
    let env = Env::new("handles");
    let mcp = env.session.mcp_handle();
    env.session
        .run_as_user(
            "script.edit",
            json!({ "path": "m.script", "old_text": "Sat;", "new_text": "Sat2;" }),
        )
        .expect("edit");
    env.session.set_mode(PermissionMode::Auto).expect("mode");

    env.session
        .reconfigure_engine(Some(("new-host".into(), "new-engine".into())), None);

    assert_eq!(env.session.mode().expect("mode"), PermissionMode::Auto);
    let undone = env.session.undo_last();
    assert!(
        undone.is_ok(),
        "the undo history is still there: {undone:?}"
    );
    // The handle made before the change starts its run on the new engine.
    env.session.set_mode(PermissionMode::Bypass).expect("mode");
    mcp.call("run.start", json!({ "path": "m.script" }))
        .expect("run");
    assert_eq!(env.last_launch().host_binary, PathBuf::from("new-host"));
    assert_eq!(env.session.started_runs().len(), 1);
    assert_eq!(env.session.started_runs()[0].actor, Actor::Mcp);
}

#[test]
fn a_run_record_names_the_plugins_that_were_off() {
    let _list = plugin_list();
    let env = Env::new("record");
    let all_on = env.run();
    set_plugins_off(&["libGmatEstimation".to_owned()]);
    let one_off = env.run();
    set_plugins_off(&[]);

    assert!(env.record(&all_on).plugins_off.is_empty());
    assert_eq!(env.record(&one_off).plugins_off, ["libGmatEstimation"]);
    assert_eq!(env.last_launch().plugins_off, ["libGmatEstimation"]);
    // A record from before this field is read, and writes none back.
    let old = serde_json::to_string(&env.record(&all_on)).expect("text");
    assert!(!old.contains("plugins_off"), "{old}");
}
