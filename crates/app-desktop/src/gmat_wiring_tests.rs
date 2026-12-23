use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use app_core::actions::{ActionOutput, MINIMAL_MISSION_SCRIPT};
use app_core::run_check::RunChecker;
use app_core::run_registry::RunLauncher;
use engine_client::{CheckError, LaunchConfig};
use engine_protocol::{CheckResultFrame, CheckTruncated};
use serde_json::json;

use crate::gmat_install::{GmatInstall, check_install, read_saved_choice};
use crate::gmat_wiring::{GmatLookup, choose_install, install_row_text};
use crate::run_config::{EngineConfig, RunAppConfig};
use crate::run_controller::RunController;
use crate::run_setup::run_startup_work;
use crate::run_test_support::{FakePlan, ScriptedLauncher};

/// A fresh folder for one test. Any earlier run with the same name is removed first.
fn scratch(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("gmat-wiring-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("scratch folder");
    root
}

/// A GMAT folder with a file under each data folder, so it is a valid install.
fn make_install(parent: &Path, name: &str) -> PathBuf {
    let install = parent.join(name);
    let data = install.join("data");
    fs::create_dir_all(data.join("planetary_ephem")).expect("ephem");
    fs::create_dir_all(data.join("gravity")).expect("gravity");
    fs::write(data.join("planetary_ephem").join("de.bsp"), b"ephem").expect("ephem file");
    fs::write(data.join("gravity").join("egm96.grv"), b"gravity").expect("gravity file");
    install
}

/// A folder with the data folders and no files in them.
fn make_skeleton(parent: &Path, name: &str) -> PathBuf {
    let folder = parent.join(name);
    fs::create_dir_all(folder.join("data").join("planetary_ephem")).expect("ephem");
    fs::create_dir_all(folder.join("data").join("gravity")).expect("gravity");
    folder
}

/// A fake pre-run checker. It records the data folder of each check and passes the check.
#[derive(Default)]
struct RecordingChecker {
    data_dirs: Mutex<Vec<Option<PathBuf>>>,
}

impl RunChecker for RecordingChecker {
    fn check(
        &self,
        config: LaunchConfig,
        _time_limit: Duration,
    ) -> Result<CheckResultFrame, CheckError> {
        self.data_dirs
            .lock()
            .expect("lock checker data dirs")
            .push(config.data_dir);
        Ok(CheckResultFrame {
            python_calls: Vec::new(),
            matlab_calls: Vec::new(),
            outputs: Vec::new(),
            files: Vec::new(),
            risks: Vec::new(),
            unknown: Vec::new(),
            truncated: CheckTruncated {
                python_calls: false,
                matlab_calls: false,
                outputs: false,
                files: false,
                risks: false,
                unknown: false,
            },
        })
    }
}

/// A controller with an engine folder that has no GMAT data, and the lookup `folders` only.
fn controller_without_data(root: &Path, choice_file: Option<PathBuf>) -> RunController {
    let host = root.join("engine-host");
    fs::write(&host, b"host").expect("host file");
    let engine = root.join("gmat-engine");
    fs::create_dir_all(&engine).expect("engine folder");
    let config = RunAppConfig {
        initial_mission: None,
        host_env: Some(OsString::from(&host)),
        engine_env: Some(OsString::from(&engine)),
        audit_path: Ok(root.join("audit.jsonl")),
        launcher: None,
        run_checker: None,
        gmat_lookup: Some(GmatLookup {
            env: None,
            choice_file,
            folders: Vec::new(),
        }),
    };
    let mut controller = RunController::new(config);
    controller.engine = Some(EngineConfig { host, engine });
    controller.install = controller.config.gmat_lookup.as_ref().map(GmatLookup::find);
    controller
}

const NO_INSTALL_BLOCK: &str = "GMAT R2026a was not found. Install it, or choose its folder. \
Choose its folder in Settings, GMAT engine.";

#[test]
fn a_found_install_reaches_the_launcher_and_the_check_as_its_data_folder() {
    let root = scratch("launch");
    let install = make_install(&root, "GMAT R2026a");
    let workspace = root.join("workspace");
    fs::create_dir_all(&workspace).expect("workspace");
    fs::write(workspace.join("Alpha.script"), MINIMAL_MISSION_SCRIPT).expect("mission");
    let host = root.join("engine-host");
    fs::write(&host, b"host").expect("host file");
    let engine = root.join("gmat-engine");
    fs::create_dir_all(&engine).expect("engine folder");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let checker = Arc::new(RecordingChecker::default());
    let config = RunAppConfig {
        initial_mission: Some(workspace.join("Alpha.script")),
        host_env: Some(OsString::from(&host)),
        engine_env: Some(OsString::from(&engine)),
        audit_path: Ok(root.join("audit.jsonl")),
        launcher: Some(Arc::clone(&launcher) as Arc<dyn RunLauncher>),
        run_checker: Some(Arc::clone(&checker) as Arc<dyn RunChecker>),
        gmat_lookup: Some(GmatLookup {
            env: Some(OsString::from(&install)),
            choice_file: None,
            folders: Vec::new(),
        }),
    };

    let outcome = run_startup_work(&config);
    let session = outcome
        .session
        .expect("a session was built")
        .expect("the session opened");
    match session.run_as_user("run.start", json!({ "path": "Alpha.script" })) {
        Ok(ActionOutput::RunStart { .. }) => {}
        other => panic!("the run did not start: {other:?}"),
    }

    let data = install.join("data");
    assert_eq!(launcher.launches(), 1);
    assert_eq!(launcher.data_dirs(), vec![Some(data)]);
}

#[test]
fn no_install_blocks_run_when_the_engine_folder_has_no_data() {
    let root = scratch("blocked");
    let controller = controller_without_data(&root, None);
    assert_eq!(
        controller.install_block().as_deref(),
        Some(NO_INSTALL_BLOCK)
    );
    let reason = controller.blocked_reason().expect("run is blocked");
    assert!(reason.contains(NO_INSTALL_BLOCK), "reason: {reason}");
}

#[test]
fn a_development_engine_with_its_own_data_runs_without_an_install() {
    let root = scratch("dev-engine");
    let mut controller = controller_without_data(&root, None);
    let engine = controller.engine.as_ref().expect("engine").engine.clone();
    let data = engine.join("data");
    fs::create_dir_all(data.join("planetary_ephem")).expect("ephem");
    fs::create_dir_all(data.join("gravity")).expect("gravity");
    fs::write(data.join("gravity").join("egm96.grv"), b"gravity").expect("gravity file");
    fs::write(data.join("planetary_ephem").join("de.bsp"), b"ephem").expect("ephem file");
    assert_eq!(controller.install_block(), None);
    controller.install = Some(GmatInstall::Missing);
    assert_eq!(controller.install_block(), None);
}

#[test]
fn applying_a_valid_folder_saves_it_and_unblocks_run() {
    let root = scratch("apply-valid");
    let choice = root.join("settings").join("gmat-install.txt");
    let mut controller = controller_without_data(&root, Some(choice.clone()));
    assert!(controller.install_block().is_some());
    let install = make_install(&root, "GMAT R2026a");
    controller
        .apply_chosen_folder(&install)
        .expect("a valid folder is applied");
    assert_eq!(controller.install_block(), None);
    assert_eq!(read_saved_choice(&choice), Some(install.clone()));
    assert_eq!(controller.installed_folder(), Some(install.as_path()));
}

#[test]
fn applying_an_empty_skeleton_is_refused_and_changes_nothing() {
    let root = scratch("apply-skeleton");
    let choice = root.join("settings").join("gmat-install.txt");
    let mut controller = controller_without_data(&root, Some(choice.clone()));
    let skeleton = make_skeleton(&root, "GMAT R2026a");
    let err = controller
        .apply_chosen_folder(&skeleton)
        .expect_err("an empty skeleton is refused");
    assert!(err.contains("need files"), "reason: {err}");
    assert_eq!(
        controller.install_block().as_deref(),
        Some(NO_INSTALL_BLOCK)
    );
    assert!(!choice.exists(), "nothing is saved for a refused folder");
}

#[test]
fn choosing_a_folder_without_a_settings_folder_is_refused() {
    let root = scratch("no-settings");
    let install = make_install(&root, "GMAT R2026a");
    let err = choose_install(None, &install).expect_err("no file to save to");
    assert!(err.contains("settings folder"), "reason: {err}");
}

#[test]
fn the_install_row_shows_the_folder_or_why_there_is_none() {
    let root = scratch("row");
    let install = make_install(&root, "GMAT R2026a");
    let found = GmatInstall::Found(install.clone());
    assert_eq!(
        install_row_text(Some(&found)),
        install.display().to_string()
    );
    assert_eq!(install_row_text(None), "Not set");
    let missing = GmatInstall::Missing;
    assert!(install_row_text(Some(&missing)).contains("not found"));
    let skeleton = make_skeleton(&root.join("empty"), "GMAT R2026a");
    let invalid = check_install(&skeleton);
    assert!(install_row_text(Some(&invalid)).contains("need files"));
}
