//! Changing the engine of an open session, and the plugins a run record names. These tests set
//! the process-wide list of turned-off plugins, so they have their own test binary.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;

use app_core::actions::{
    ActionError, ActionOutput, ActionSession, CallOutcome, MINIMAL_MISSION_SCRIPT,
};
use app_core::audit::{Actor, AuditLog, RotationConfig};
use app_core::permissions::PermissionMode;
use app_core::run_check::{CleanChecker, RunChecker};
use app_core::run_registry::{LaunchedRun, RunControl, RunLaunchError, RunLauncher};
use app_core::runs::RunRecord;
use app_core::set_plugins_off;
use engine_client::{CheckError, LaunchConfig, RunEnd, RunEvent};
use engine_protocol::{CheckResultFrame, EndStatus};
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

/// Takes the session out of `env` to be rebuilt, and leaves a spare one in its place.
fn take_session(env: &mut Env) -> ActionSession {
    let audit = AuditLog::open(env.root.join("spare.jsonl"), RotationConfig::default());
    let spare = ActionSession::new(env.root.join("workspace"), Arc::new(audit.expect("audit")));
    std::mem::replace(&mut env.session, spare.expect("session"))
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

/// Gives a clean check, after it has changed the engine setup the way the window can.
struct SwitchingChecker(Box<dyn Fn() + Send + Sync>);

impl RunChecker for SwitchingChecker {
    fn check(
        &self,
        config: LaunchConfig,
        time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        (self.0)();
        CleanChecker.check(config, time_limit)
    }
}

fn assert_stale_start_refused<T: std::fmt::Debug>(result: Result<T, ActionError>, env: &Env) {
    let message = result.expect_err("nothing starts").to_string();
    assert!(message.contains("engine setup changed"), "{message}");
    assert!(env.launcher.0.lock().expect("configs").is_empty());
    assert_eq!(env.session.run_folder_count().expect("count"), 0);
    assert!(!env.session.has_open_runs(), "the slot is free again");
}

#[test]
fn a_plugin_turned_off_during_the_check_stops_the_launch() {
    let _list = plugin_list();
    let mut env = Env::new("switch-plugin");
    let off = || set_plugins_off(&["libGmatEstimation".to_owned()]);
    let checked =
        take_session(&mut env).with_run_checker(Arc::new(SwitchingChecker(Box::new(off))));
    env.session = checked;
    env.session.set_mode(PermissionMode::Bypass).expect("mode");
    let mcp = env.session.mcp_handle();

    let stale = mcp.call("run.start", json!({ "path": "m.script" }));
    assert_stale_start_refused(stale, &env);

    // The next check sees the new list, so the run starts with it.
    let again = mcp.call("run.start", json!({ "path": "m.script" }));
    let launched = env.last_launch().plugins_off;
    set_plugins_off(&[]);
    again.expect("run");
    assert_eq!(launched, ["libGmatEstimation"]);
}

#[test]
fn an_engine_switched_during_the_check_stops_the_launch() {
    let _list = plugin_list();
    let mut env = Env::new("switch-engine");
    let session: Arc<OnceLock<Weak<ActionSession>>> = Arc::default();
    let seen = Arc::clone(&session);
    let switch = move || {
        let session = seen.get().and_then(Weak::upgrade).expect("session");
        session.reconfigure_engine(Some(("new-host".into(), "new-engine".into())), None);
    };
    let checked =
        take_session(&mut env).with_run_checker(Arc::new(SwitchingChecker(Box::new(switch))));
    let checked = Arc::new(checked);
    session.set(Arc::downgrade(&checked)).expect("set once");
    checked.set_mode(PermissionMode::Bypass).expect("mode");

    let stale = checked
        .mcp_handle()
        .call("run.start", json!({ "path": "m.script" }));

    assert_stale_start_refused(stale, &env);
    assert!(!checked.has_open_runs());
}

#[test]
fn a_switch_between_the_card_and_allow_stops_the_launch() {
    let _list = plugin_list();
    let env = Env::new("switch-card");
    let agent = env.session.agent_handle();
    let request = match agent.call("run.start", json!({ "path": "m.script" })) {
        Ok(CallOutcome::Pending { request }) => request.id,
        other => panic!("expected a card, got {other:?}"),
    };

    env.session
        .reconfigure_engine(Some(("new-host".into(), "new-engine".into())), None);

    assert_stale_start_refused(env.session.approve(&request), &env);
}
