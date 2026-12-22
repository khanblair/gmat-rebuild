//! Ignored integration tests against the real GMAT engine host.
//!
//! Run manually with `GMAT_HOST` and `GMAT_ENGINE` set:
//! `cargo test -p app-desktop run_real_engine_tests -- --ignored`

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::{TestAppContext, component::ActiveTheme as _, test::TestWindowExt as _};
use ui::components::{RunOutcome, RunPhase};

use crate::run_config::RunAppConfig;
use crate::run_test_support::{open_window, pump_until_with_timeout, settle, start_via_click};

static REAL_TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct RealEngineEnv {
    root: PathBuf,
    mission: PathBuf,
    audit_path: PathBuf,
}

impl RealEngineEnv {
    fn with_fixture(fixture_name: &str) -> Self {
        let id = REAL_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = env::temp_dir().join(format!("gmat-desktop-real-{}-{id}", std::process::id()));
        let workspace = root.join("workspace");
        fs::create_dir_all(&workspace).expect("create temp workspace");
        let fixtures_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let src = fixtures_dir.join(fixture_name);
        let mission = workspace.join(fixture_name);
        fs::copy(&src, &mission).expect("copy fixture script into workspace");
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
        }
    }
}

impl Drop for RealEngineEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[gpui_kit::test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE"]
fn real_engine_simple_script_ends_completed(cx: &mut TestAppContext) {
    let env = RealEngineEnv::with_fixture("simple.script");
    let (shell, cx) = open_window(cx, env.config());

    start_via_click(cx);
    pump_until_with_timeout(cx, &shell, Duration::from_secs(60), |view| {
        matches!(view.run_status().phase, RunPhase::Ended(_))
    });

    cx.update(|window, cx| {
        assert_eq!(
            shell.read(cx).run_status().phase,
            RunPhase::Ended(RunOutcome::Completed)
        );
        assert!(
            window
                .find("run-outcome-badge")
                .label()
                .unwrap_or("")
                .starts_with("Completed")
        );
        assert!(!shell.read(cx).runner().expect("runner").is_polling());
    });
}

#[gpui_kit::test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE"]
fn real_engine_target_not_converged_never_shows_completed(cx: &mut TestAppContext) {
    let env = RealEngineEnv::with_fixture("target-not-converged.script");
    let (shell, cx) = open_window(cx, env.config());

    start_via_click(cx);
    pump_until_with_timeout(cx, &shell, Duration::from_secs(60), |view| {
        matches!(view.run_status().phase, RunPhase::Ended(_))
    });

    cx.update(|window, cx| {
        let theme = cx.theme();
        assert_eq!(
            shell.read(cx).run_status().phase,
            RunPhase::Ended(RunOutcome::NotConverged)
        );
        assert_ne!(RunOutcome::NotConverged.color(theme), theme.success);
        let badge = window.find("run-outcome-badge");
        let label = badge.label().expect("badge label");
        assert!(label.starts_with("Not converged"), "got: {label}");
        assert!(!label.contains("Completed"));
        assert!(!shell.read(cx).runner().expect("runner").is_polling());
    });
}

#[gpui_kit::test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE"]
fn real_engine_closing_during_long_propagate_stops_and_removes_window(cx: &mut TestAppContext) {
    let env = RealEngineEnv::with_fixture("long-propagate.script");
    let (shell, vcx) = open_window(cx, env.config());

    start_via_click(vcx);
    pump_until_with_timeout(vcx, &shell, Duration::from_secs(30), |view| {
        matches!(
            view.run_status().phase,
            RunPhase::Loading | RunPhase::Running
        )
    });

    let allow_now = vcx.update(|window, cx| {
        shell.update(cx, |this, cx| this.handle_window_should_close(window, cx))
    });
    assert!(!allow_now, "window must wait for live run to stop");
    settle(vcx);

    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let closed = cx.read(|cx| {
            shell
                .read(cx)
                .runner()
                .is_some_and(|r| r.can_close_immediately())
                && cx.windows().is_empty()
        });
        if closed {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "window did not stop real engine and close within 30 s"
        );
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(25));
    }
}
