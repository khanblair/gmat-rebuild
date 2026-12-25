//! Ignored integration tests against the real GMAT engine host.
//!
//! Run manually with `GMAT_HOST` and `GMAT_ENGINE` set:
//! `cargo test -p app-desktop run_real_engine_tests -- --ignored`

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::{
    App, Entity, TestAppContext, VisualTestContext, component::ActiveTheme as _,
    test::TestWindowExt as _,
};
use ui::components::{
    OutputTreeRow, OutputTreeState, ParsedReport, ReportViewerState, RunOutcome, RunOutputFileKind,
    RunPhase,
};

use crate::run_config::RunAppConfig;
use crate::run_test_support::{open_window, pump_until_with_timeout, settle, start_via_click};
use crate::shell::MainWindow;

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
            run_checker: None,
            gmat_lookup: None,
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
                .starts_with("Succeeded")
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
        assert!(!label.contains("Succeeded"));
        assert!(!shell.read(cx).runner().expect("runner").is_polling());
    });
}

/// Pumps the window until `ready` holds, for up to 60 s. Used for real runs.
fn pump_real_until(
    cx: &mut VisualTestContext,
    shell: &Entity<MainWindow>,
    mut ready: impl FnMut(&MainWindow, &App) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        settle(cx);
        if cx.update(|_, app| ready(shell.read(app), app)) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the real run"
        );
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn lists_result_report(view: &MainWindow, app: &App) -> bool {
    matches!(
        view.output_tree().read(app).state(),
        OutputTreeState::Filled(runs) if runs.iter().any(|run| {
            run.files
                .iter()
                .any(|file| file.name == "result.txt" && file.kind == RunOutputFileKind::Report)
        })
    )
}

#[gpui_kit::test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE"]
fn real_engine_report_run_lists_opens_and_keeps_engine_messages(cx: &mut TestAppContext) {
    let env = RealEngineEnv::with_fixture("simple.script");
    let (shell, cx) = open_window(cx, env.config());

    start_via_click(cx);
    pump_real_until(cx, &shell, |view, app| {
        matches!(view.run_status().phase, RunPhase::Ended(_)) && lists_result_report(view, app)
    });

    // Open result.txt from the tree. The first Down enters the list, so the
    // target row needs its index plus one more Down.
    let index = cx.update(|_, app| {
        shell
            .read(app)
            .output_tree()
            .read(app)
            .rows()
            .iter()
            .position(|row| matches!(row, OutputTreeRow::File { name, .. } if name == "result.txt"))
            .expect("result.txt is a row of the output tree")
    });
    cx.update(|window, app| {
        let handle = shell
            .read(app)
            .output_tree()
            .read(app)
            .focus_handle()
            .clone();
        handle.focus(window, app);
    });
    cx.simulate_keystrokes(&format!("{}enter", "down ".repeat(index + 1)));
    settle(cx);

    pump_real_until(cx, &shell, |view, app| {
        view.report_viewer().is_some_and(|viewer| {
            matches!(viewer.read(app).state(), ReportViewerState::Filled { .. })
        })
    });

    cx.update(|window, app| {
        let view = shell.read(app);
        let viewer = view.report_viewer().expect("report viewer open").read(app);
        let ReportViewerState::Filled {
            report: ParsedReport::Table(table),
            ..
        } = viewer.state()
        else {
            panic!("result.txt is not shown as a table");
        };
        assert!(
            table
                .headers
                .iter()
                .any(|header| header.contains("ElapsedSecs")),
            "headers: {:?}",
            table.headers
        );
        assert!(!table.rows.is_empty(), "report has no rows");
        assert!(window.try_find("report-viewer-table").is_some());
    });

    cx.update(|_, app| {
        let runner = shell.read(app).runner().expect("runner");
        assert!(
            runner.run_logs.iter().any(|store| store.has_lines()),
            "Messages holds no engine log lines"
        );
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
