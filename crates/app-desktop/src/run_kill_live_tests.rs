//! Ignored integration test: killing the real engine host during a run ends the run as a run error
//! and leaves the window open.
//!
//! Run manually with `GMAT_HOST` and `GMAT_ENGINE` set:
//! `cargo test -p app-desktop run_kill_live_tests -- --ignored`
//! The host is found as a child process of the test process, so it must be launched from there.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gpui_kit::{TestAppContext, test::TestWindowExt as _};
use ui::components::{RunOutcome, RunPhase};

use crate::run_config::RunAppConfig;
use crate::run_test_support::{open_window, pump_until_with_timeout, start_via_click};

static KILL_TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct KillEnv {
    root: PathBuf,
    mission: PathBuf,
    audit_path: PathBuf,
}

impl KillEnv {
    fn with_fixture(fixture_name: &str) -> Self {
        let id = KILL_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = env::temp_dir().join(format!("gmat-desktop-kill-{}-{id}", std::process::id()));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create temp workspace");
        let fixtures_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let mission = workspace.join(fixture_name);
        fs::copy(fixtures_dir.join(fixture_name), &mission).expect("copy fixture script");
        let audit_path = root.join("audit.jsonl");
        Self {
            root,
            mission,
            audit_path,
        }
    }

    fn config(&self) -> RunAppConfig {
        let host = env::var_os("GMAT_HOST").expect("GMAT_HOST must be set for ignored tests");
        let engine = env::var_os("GMAT_ENGINE").expect("GMAT_ENGINE must be set for ignored tests");
        RunAppConfig {
            initial_mission: Some(self.mission.clone()),
            host_env: Some(host),
            engine_env: Some(engine),
            audit_path: Ok(self.audit_path.clone()),
            launcher: None,
            run_checker: None,
            gmat_lookup: None,
        }
    }
}

impl Drop for KillEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Process ids of the children of this test process, which include the engine host.
fn child_pids() -> Vec<u32> {
    let output = Command::new("pgrep")
        .args(["-P", &std::process::id().to_string()])
        .output()
        .expect("run pgrep");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect()
}

#[gpui_kit::test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE"]
fn real_engine_host_killed_mid_run_ends_as_run_error_and_window_stays(cx: &mut TestAppContext) {
    let env = KillEnv::with_fixture("long-propagate.script");
    let (shell, vcx) = open_window(cx, env.config());

    start_via_click(vcx);
    pump_until_with_timeout(vcx, &shell, Duration::from_secs(30), |view| {
        matches!(view.run_status().phase, RunPhase::Running)
    });

    let pids = child_pids();
    assert!(!pids.is_empty(), "no engine host found as a child process");
    for pid in pids {
        let _ = Command::new("kill")
            .args(["-KILL", &pid.to_string()])
            .status();
    }

    pump_until_with_timeout(vcx, &shell, Duration::from_secs(60), |view| {
        matches!(view.run_status().phase, RunPhase::Ended(_))
    });

    vcx.update(|window, cx| {
        assert_eq!(
            shell.read(cx).run_status().phase,
            RunPhase::Ended(RunOutcome::RunError)
        );
        assert!(window.try_find("run-outcome-badge").is_some());
    });
    assert!(
        !cx.read(|cx| cx.windows().is_empty()),
        "the window closed after the host was killed"
    );
}
