//! End-to-end CLI checks. They need a built engine host and GMAT engine.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use app_core::run_store::RunStore;
use app_core::runs::{RunOutcome, RunState};

const CASES: &[(&str, i32)] = &[
    ("target-converges.script", 0),
    ("target-not-converged.script", 4),
];

#[test]
fn dead_host_records_run_error() {
    let root = temporary_workspace();
    let workspace = root.join("workspace");
    let engine = root.join("engine");
    fs::create_dir_all(&workspace).expect("create workspace");
    fs::create_dir_all(&engine).expect("create engine folder");
    let mission = workspace.join("mission.script");
    fs::write(&mission, "Create Spacecraft Sat;\nBeginMissionSequence;\n").expect("create mission");

    let output = Command::new(env!("CARGO_BIN_EXE_app-cli"))
        .arg("run")
        .arg(&mission)
        .arg("--workspace")
        .arg(&workspace)
        .arg("--host")
        .arg("/usr/bin/false")
        .arg("--engine")
        .arg(&engine)
        .output()
        .expect("run CLI with dead host");
    let store = RunStore::open(&workspace).expect("open run store");
    let records = store.list().expect("list saved records");
    assert_eq!(
        output.status.code(),
        Some(6),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].state, RunState::Ended);
    assert_eq!(records[0].outcome, Some(RunOutcome::RunError));
    assert!(records[0].reason.is_some());

    let _ = fs::remove_dir_all(root);
}

#[test]
fn missing_host_saves_run_error_but_exits_as_setup_error() {
    let root = temporary_workspace();
    let workspace = root.join("workspace");
    let engine = root.join("engine");
    fs::create_dir_all(&workspace).expect("create workspace");
    fs::create_dir_all(&engine).expect("create engine folder");
    let mission = workspace.join("mission.script");
    fs::write(&mission, "Create Spacecraft Sat;\nBeginMissionSequence;\n").expect("create mission");

    let output = Command::new(env!("CARGO_BIN_EXE_app-cli"))
        .arg("run")
        .arg(&mission)
        .arg("--workspace")
        .arg(&workspace)
        .arg("--host")
        .arg(root.join("missing-host"))
        .arg("--engine")
        .arg(&engine)
        .output()
        .expect("run CLI with missing host");
    let store = RunStore::open(&workspace).expect("open run store");
    let records = store.list().expect("list saved records");
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].state, RunState::Ended);
    assert_eq!(records[0].outcome, Some(RunOutcome::RunError));
    assert!(
        records[0]
            .reason
            .as_deref()
            .is_some_and(|reason| reason.contains("missing-host"))
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("missing-host"));

    let _ = fs::remove_dir_all(root);
}

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE and runs the engine under sandbox-exec"]
fn binary_runs_fixture_missions() {
    let host = env::var_os("GMAT_HOST").expect("GMAT_HOST must be set");
    let engine = env::var_os("GMAT_ENGINE").expect("GMAT_ENGINE must be set");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let workspace = temporary_workspace();
    fs::create_dir_all(&workspace).expect("create workspace");
    for (name, _) in CASES {
        fs::copy(source.join(name), workspace.join(name)).expect("copy fixture");
    }

    for (name, expected_code) in CASES {
        let output = Command::new(env!("CARGO_BIN_EXE_app-cli"))
            .arg("run")
            .arg(workspace.join(name))
            .arg("--workspace")
            .arg(&workspace)
            .arg("--host")
            .arg(&host)
            .arg("--engine")
            .arg(&engine)
            .output()
            .expect("run app-cli");
        assert_eq!(
            output.status.code(),
            Some(*expected_code),
            "{} failed: {}",
            name,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let _ = fs::remove_dir_all(workspace);
}

static NEXT_WORKSPACE: AtomicUsize = AtomicUsize::new(0);

fn temporary_workspace() -> PathBuf {
    // A per-process counter keeps names unique even when two tests start in the same clock tick.
    let index = NEXT_WORKSPACE.fetch_add(1, Ordering::Relaxed);
    env::temp_dir().join(format!("app-cli-live-{}-{index}", std::process::id()))
}
