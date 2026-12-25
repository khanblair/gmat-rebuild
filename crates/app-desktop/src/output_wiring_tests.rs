//! Headless window tests: the output tree and report viewer on real runs,
//! with a fake launcher that writes report files into the run's output folder.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app_core::run_registry::{LaunchedRun, RunLaunchError, RunLauncher};
use engine_client::LaunchConfig;
use gpui_kit::{
    App, Entity, TestAppContext, VisualTestContext,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use ui::components::{
    MAX_REPORT_BYTES, OutputTreeState, ParsedReport, ReportViewer, ReportViewerState, RunOutcome,
    RunOutputFileKind,
};

use crate::output_wiring::ReadTicket;
use crate::run_test_support::{
    FakePlan, LiveEnv, ScriptedLauncher, open_window, settle, start_via_keyboard,
};
use crate::shell::MainWindow;

const SAMPLE_REPORT: &str = "\
DefaultSC.ElapsedSecs     DefaultSC.SMA             DefaultSC.ECC
23566.79614306195         42165.07539926562         5.030588804745076e-07
";

const CUT_NOTICE: &str = "Showing the first 2 MiB of this report. The rest is not shown.";

/// Runs the scripted plan after writing `files` into the run's `output` folder.
struct ReportWriter {
    inner: Arc<ScriptedLauncher>,
    files: Vec<(&'static str, Vec<u8>)>,
    output_dirs: Arc<Mutex<Vec<PathBuf>>>,
}

impl RunLauncher for ReportWriter {
    fn launch(&self, config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        let output = config.run_dir.join("output");
        fs::create_dir_all(&output).expect("create output folder");
        for (name, bytes) in &self.files {
            fs::write(output.join(name), bytes).expect("write report file");
        }
        self.output_dirs
            .lock()
            .expect("lock output dirs")
            .push(output);
        self.inner.launch(config)
    }
}

/// The launcher to hand to the config, and the output folders it has used.
struct WriterSetup {
    launcher: Arc<dyn RunLauncher>,
    output_dirs: Arc<Mutex<Vec<PathBuf>>>,
}

fn writer_with(files: Vec<(&'static str, Vec<u8>)>) -> WriterSetup {
    let output_dirs = Arc::new(Mutex::new(Vec::new()));
    let launcher: Arc<dyn RunLauncher> = Arc::new(ReportWriter {
        inner: ScriptedLauncher::new(FakePlan::Complete),
        files,
        output_dirs: Arc::clone(&output_dirs),
    });
    WriterSetup {
        launcher,
        output_dirs,
    }
}

fn pump_app_until(
    cx: &mut VisualTestContext,
    shell: &Entity<MainWindow>,
    mut ready: impl FnMut(&MainWindow, &App) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        settle(cx);
        if cx.update(|_, app| ready(shell.read(app), app)) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for state");
        cx.executor().advance_clock(Duration::from_millis(60));
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn tree_state(shell: &MainWindow, app: &App) -> OutputTreeState {
    shell.output_tree().read(app).state().clone()
}

/// Waits until the tree lists exactly one run whose files have been listed.
fn wait_for_one_run(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    pump_app_until(cx, shell, |view, app| match tree_state(view, app) {
        OutputTreeState::Filled(runs) => runs.len() == 1 && !runs[0].files.is_empty(),
        _ => false,
    });
}

/// Focuses the tree and presses keys that open its third row (the first file, after the run
/// record row).
fn open_first_file_by_keyboard(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    cx.update(|window, cx| {
        let handle = shell.read(cx).output_tree().read(cx).focus_handle().clone();
        handle.focus(window, cx);
    });
    cx.simulate_keystrokes("down down down enter");
    settle(cx);
}

fn wait_for_report(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    pump_app_until(cx, shell, |view, app| {
        view.report_viewer().is_some_and(|viewer| {
            !matches!(viewer.read(app).state(), ReportViewerState::Loading { .. })
        })
    });
}

fn viewer_state(shell: &MainWindow, app: &App) -> Option<ReportViewerState> {
    shell
        .report_viewer()
        .map(|viewer| viewer.read(app).state().clone())
}

fn viewer_entity(shell: &MainWindow) -> Option<Entity<ReportViewer>> {
    shell.report_viewer().cloned()
}

#[gpui_kit::test]
fn runs_are_listed_after_a_run_ends(cx: &mut TestAppContext) {
    let env = LiveEnv::new("output-list");
    let setup = writer_with(vec![("ReportFile1.txt", SAMPLE_REPORT.as_bytes().to_vec())]);
    let (shell, cx) = open_window(
        cx,
        env.config_with_launcher(env.mission_a.clone(), Some(setup.launcher.clone())),
    );
    pump_app_until(cx, &shell, |view, app| {
        tree_state(view, app) == OutputTreeState::Filled(Vec::new())
    });

    start_via_keyboard(&shell, cx);
    wait_for_one_run(cx, &shell);

    cx.update(|window, cx| {
        let view = shell.read(cx);
        let OutputTreeState::Filled(runs) = tree_state(view, cx) else {
            panic!("tree is not filled");
        };
        assert_eq!(runs[0].mission_name, "Alpha.script");
        assert_eq!(runs[0].outcome, RunOutcome::Completed);
        assert_eq!(runs[0].files[0].name, "ReportFile1.txt");
        assert_eq!(runs[0].files[0].kind, RunOutputFileKind::Report);
        // The run, its record row and its report.
        assert_eq!(view.output_tree().read(cx).rows().len(), 3);
        assert!(window.try_find("output-tree").is_some());
    });
}

#[gpui_kit::test]
fn report_opens_with_its_values_from_the_keyboard(cx: &mut TestAppContext) {
    let env = LiveEnv::new("output-open");
    let setup = writer_with(vec![("ReportFile1.txt", SAMPLE_REPORT.as_bytes().to_vec())]);
    let (shell, cx) = open_window(
        cx,
        env.config_with_launcher(env.mission_a.clone(), Some(setup.launcher.clone())),
    );
    start_via_keyboard(&shell, cx);
    wait_for_one_run(cx, &shell);

    open_first_file_by_keyboard(cx, &shell);
    wait_for_report(cx, &shell);

    cx.update(|window, cx| {
        let view = shell.read(cx);
        let state = viewer_state(view, cx).expect("report viewer open");
        let ReportViewerState::Filled {
            name,
            report: ParsedReport::Table(table),
        } = state
        else {
            panic!("report is not a filled table");
        };
        assert_eq!(name.as_deref(), Some("ReportFile1.txt"));
        assert_eq!(table.headers[0], "DefaultSC.ElapsedSecs");
        assert_eq!(table.rows[0][0], "23566.79614306195");
        assert_eq!(table.rows[0][2], "5.030588804745076e-07");
        assert!(
            viewer_entity(view)
                .expect("viewer")
                .read(cx)
                .cut_notice()
                .is_none()
        );
        assert!(window.try_find("report-viewer-table").is_some());
    });
}

#[gpui_kit::test]
fn large_report_is_cut_and_says_so(cx: &mut TestAppContext) {
    let env = LiveEnv::new("output-cut");
    let huge = vec![b'x'; MAX_REPORT_BYTES + 1024 * 1024];
    let setup = writer_with(vec![("Huge.txt", huge)]);
    let (shell, cx) = open_window(
        cx,
        env.config_with_launcher(env.mission_a.clone(), Some(setup.launcher.clone())),
    );
    start_via_keyboard(&shell, cx);
    wait_for_one_run(cx, &shell);

    open_first_file_by_keyboard(cx, &shell);
    wait_for_report(cx, &shell);

    cx.update(|window, cx| {
        let view = shell.read(cx);
        let viewer = viewer_entity(view).expect("report viewer open");
        assert!(matches!(
            viewer.read(cx).state(),
            ReportViewerState::Filled { .. }
        ));
        assert_eq!(viewer.read(cx).cut_notice(), Some(CUT_NOTICE));
        assert!(window.try_find("report-viewer-cut").is_some());
        assert!(window.try_find_by_label(CUT_NOTICE).is_some());
    });
}

#[gpui_kit::test]
fn mission_switch_replaces_the_list_and_drops_a_late_read(cx: &mut TestAppContext) {
    let env = LiveEnv::new("output-switch");
    let setup = writer_with(vec![("ReportFile1.txt", SAMPLE_REPORT.as_bytes().to_vec())]);
    let (shell, cx) = open_window(
        cx,
        env.config_with_launcher(env.mission_a.clone(), Some(setup.launcher.clone())),
    );
    start_via_keyboard(&shell, cx);
    wait_for_one_run(cx, &shell);
    open_first_file_by_keyboard(cx, &shell);
    wait_for_report(cx, &shell);

    let mission_b = env.mission_b.clone();
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| this.open_mission(mission_b, cx));
    });
    pump_app_until(cx, &shell, |view, app| {
        view.mission_name() == Some("Beta.script")
            && matches!(tree_state(view, app), OutputTreeState::Filled(runs) if runs.is_empty())
    });
    cx.update(|_, cx| {
        assert!(shell.read(cx).report_viewer().is_none());
    });

    // A read that started for mission A and finishes after the switch must be dropped.
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            let stale_epoch = this.runner().expect("runner").generation.wrapping_sub(1);
            let current_seq = this.output.read_seq;
            let text = crate::output_load::ReportText {
                text: SAMPLE_REPORT.to_owned(),
                cut: false,
            };
            let ticket = ReadTicket {
                epoch: stale_epoch,
                seq: current_seq,
                name: "ReportFile1.txt".to_owned(),
            };
            this.apply_report_read(ticket, Ok(text), window, cx);
        });
    });
    settle(cx);
    cx.update(|_, cx| {
        assert!(shell.read(cx).report_viewer().is_none());
    });
}

#[gpui_kit::test]
fn a_superseded_report_read_is_dropped(cx: &mut TestAppContext) {
    let env = LiveEnv::new("output-superseded");
    let setup = writer_with(vec![("ReportFile1.txt", SAMPLE_REPORT.as_bytes().to_vec())]);
    let (shell, cx) = open_window(
        cx,
        env.config_with_launcher(env.mission_a.clone(), Some(setup.launcher.clone())),
    );
    start_via_keyboard(&shell, cx);
    wait_for_one_run(cx, &shell);
    open_first_file_by_keyboard(cx, &shell);
    wait_for_report(cx, &shell);

    // A later selection bumps the read sequence; an older result must not replace it.
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            let epoch = this.runner().expect("runner").generation;
            let stale_seq = this.output.read_seq.wrapping_sub(1);
            let stale = crate::output_load::ReportText {
                text: "Stale  Text\nnope\n".to_owned(),
                cut: false,
            };
            let ticket = ReadTicket {
                epoch,
                seq: stale_seq,
                name: "Stale.txt".to_owned(),
            };
            this.apply_report_read(ticket, Ok(stale), window, cx);
        });
    });
    settle(cx);
    cx.update(|_, cx| {
        let state = viewer_state(shell.read(cx), cx).expect("viewer");
        assert!(matches!(
            state,
            ReportViewerState::Filled { name: Some(ref n), .. } if n == "ReportFile1.txt"
        ));
    });
}

#[gpui_kit::test]
fn report_read_error_is_shown(cx: &mut TestAppContext) {
    let env = LiveEnv::new("output-read-error");
    let setup = writer_with(vec![("ReportFile1.txt", SAMPLE_REPORT.as_bytes().to_vec())]);
    let output_dirs = Arc::clone(&setup.output_dirs);
    let (shell, cx) = open_window(
        cx,
        env.config_with_launcher(env.mission_a.clone(), Some(setup.launcher.clone())),
    );
    start_via_keyboard(&shell, cx);
    wait_for_one_run(cx, &shell);

    // Remove the file after it was listed, so the read fails.
    let output = output_dirs.lock().expect("lock output dirs")[0].clone();
    fs::remove_file(output.join("ReportFile1.txt")).expect("remove report file");

    open_first_file_by_keyboard(cx, &shell);
    wait_for_report(cx, &shell);

    cx.update(|window, cx| {
        let state = viewer_state(shell.read(cx), cx).expect("viewer");
        let ReportViewerState::Missing { detail, .. } = state else {
            panic!("read error is not shown as missing");
        };
        assert!(detail.unwrap_or_default().contains("ReportFile1.txt"));
        assert!(window.try_find("report-viewer-missing").is_some());
    });
}

#[test]
fn engine_log_files_are_logs_and_reports_stay_reports() {
    use crate::output_load::file_kind;
    assert_eq!(file_kind("output/GmatLog.txt"), RunOutputFileKind::Log);
    assert_eq!(file_kind("output/gmatlog_run2.TXT"), RunOutputFileKind::Log);
    assert_eq!(file_kind("output/engine.log"), RunOutputFileKind::Log);
    assert_eq!(file_kind("output/report.txt"), RunOutputFileKind::Report);
    assert_eq!(file_kind("output/orbit.png"), RunOutputFileKind::Plot);
}
