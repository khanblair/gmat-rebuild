//! Headless window tests for `OutputTree` and `ReportViewer`.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Entity, TestAppContext, VisualTestContext,
    base::Root,
    px, size,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use ui::components::{
    MAX_REPORT_BYTES, OutputTreeEvent, OutputTreeState, ReportLimitReason, ReportViewerState,
    RunOutcome, RunOutputFile, RunOutputFileKind, RunRecord,
};

use crate::{actions, panels::work_area::WorkTab, shell::MainWindow};

fn open_window(cx: &mut TestAppContext) -> (Entity<MainWindow>, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        actions::bind_keys(cx);
        cx.set_reduce_motion(true);
    });

    let mut shell: Option<Entity<MainWindow>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| MainWindow::new(window, cx));
        shell = Some(view.clone());
        Root::new(view, window, cx)
    });
    visual_cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(visual_cx);
    (shell.expect("main window created"), visual_cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn sample_runs() -> Vec<RunRecord> {
    vec![
        RunRecord {
            id: "old".to_owned(),
            mission_name: "Alpha.script".to_owned(),
            started_at: "2026-12-22T09:00:00Z".to_owned(),
            outcome: RunOutcome::Completed,
            reason: None,
            files: vec![],
        },
        RunRecord {
            id: "mid".to_owned(),
            mission_name: "Beta.script".to_owned(),
            started_at: "2026-12-22T10:00:00Z".to_owned(),
            outcome: RunOutcome::NotConverged,
            reason: Some("Apogee off by 120 km".to_owned()),
            files: vec![],
        },
        RunRecord {
            id: "new".to_owned(),
            mission_name: "Gamma.script".to_owned(),
            started_at: "2026-12-22T11:00:00Z".to_owned(),
            outcome: RunOutcome::Unverified,
            reason: None,
            files: vec![RunOutputFile {
                id: "rep-1".to_owned(),
                name: "ReportFile1.txt".to_owned(),
                kind: RunOutputFileKind::Report,
            }],
        },
    ]
}

#[gpui_kit::test]
fn output_section_shows_no_runs_yet_initially(cx: &mut TestAppContext) {
    let (_, cx) = open_window(cx);
    cx.update(|window, _| {
        let output = window.find("output-section");
        assert!(output.bounds().size.height > px(0.0));
        assert!(window.try_find("output-tree-empty").is_some());
        let empty = window.find_by_label("No runs yet");
        assert!(empty.bounds().size.width > px(0.0));
    });
}

#[gpui_kit::test]
fn output_tree_renders_all_states_and_keyboard_opens_file(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx);
    check_output_loading_and_error(&shell, cx);
    check_output_filled_and_keyboard(&shell, cx);
}

fn check_output_loading_and_error(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_output_state(OutputTreeState::Loading, cx);
        });
    });
    settle(cx);
    cx.update(|window, _| {
        assert!(window.try_find("output-tree-loading").is_some());
        assert!(window.try_find_by_label("Loading runs").is_some());
    });

    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_output_state(OutputTreeState::Error("Disk read failed".to_owned()), cx);
        });
    });
    settle(cx);
    cx.update(|window, _| {
        assert!(window.try_find("output-tree-error").is_some());
        assert!(
            window
                .try_find_by_label("Could not load runs: Disk read failed")
                .is_some()
        );
    });
}

fn check_output_filled_and_keyboard(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    let opened: Rc<RefCell<Vec<(String, String)>>> = Rc::new(RefCell::new(Vec::new()));
    let opened_sub = opened.clone();
    let _sub = cx.update(|_, cx| {
        let tree = shell.read(cx).output_tree().clone();
        cx.subscribe(&tree, move |_, event, _| {
            if let OutputTreeEvent::OpenFile { run_id, file_id } = event {
                opened_sub
                    .borrow_mut()
                    .push((run_id.clone(), file_id.clone()));
            }
        })
    });

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.set_output_state(OutputTreeState::Filled(sample_runs()), cx);
            let handle = this.output_tree().read(cx).focus_handle().clone();
            handle.focus(window, cx);
        });
    });
    settle(cx);

    cx.update(|window, _| {
        assert!(window.try_find("output-tree").is_some());
        let first = window.find("output-row-0");
        assert_eq!(
            first.label(),
            Some("Gamma.script, 2026-12-22T11:00:00Z, Unverified")
        );
        assert!(
            window
                .try_find_by_label(
                    "Beta.script, 2026-12-22T10:00:00Z, Not converged, Apogee off by 120 km"
                )
                .is_some()
        );
        assert!(
            window
                .try_find_by_label("Alpha.script, 2026-12-22T09:00:00Z, Succeeded")
                .is_some()
        );
    });

    // The run, its record row, then its first file.
    cx.simulate_keystrokes("down down down enter");
    settle(cx);
    assert_eq!(
        *opened.borrow(),
        vec![("new".to_owned(), "rep-1".to_owned())]
    );
}

#[gpui_kit::test]
fn report_viewer_renders_all_states_through_data_model(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx);
    check_report_non_filled_states(&shell, cx);
    check_report_table_and_ragged(&shell, cx);
}

fn check_report_non_filled_states(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.open_report(
                ReportViewerState::Loading {
                    name: Some("ReportFile1.txt".to_owned()),
                },
                window,
                cx,
            );
        });
    });
    settle(cx);
    cx.update(|window, cx| {
        assert_eq!(shell.read(cx).active_tab(), WorkTab::Report);
        assert!(window.try_find("report-viewer-loading").is_some());
        assert!(
            window
                .try_find_by_label("Loading ReportFile1.txt")
                .is_some()
        );
    });

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.open_report(
                ReportViewerState::Missing {
                    name: Some("ReportFile1.txt".to_owned()),
                    detail: None,
                },
                window,
                cx,
            );
        });
    });
    settle(cx);
    cx.update(|window, _| {
        assert!(window.try_find("report-viewer-missing").is_some());
    });

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.open_report(
                ReportViewerState::TooLarge {
                    name: Some("Huge.txt".to_owned()),
                    byte_len: MAX_REPORT_BYTES + 1,
                    row_count: None,
                    reason: ReportLimitReason::Bytes,
                },
                window,
                cx,
            );
        });
    });
    settle(cx);
    cx.update(|window, _| {
        assert!(window.try_find("report-viewer-too-large").is_some());
    });
}

fn check_report_table_and_ragged(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    let sample = "\
DefaultSC.ElapsedSecs     DefaultSC.SMA             DefaultSC.ECC
23566.79614306195         42165.07539926562         5.030588804745076e-07
";
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            let state = ReportViewerState::from_raw_text(Some("Sample.txt".to_owned()), sample);
            this.open_report(state, window, cx);
        });
    });
    settle(cx);
    cx.update(|window, _| {
        assert!(window.try_find("report-viewer-table").is_some());
        assert!(window.try_find_by_label("Report data table").is_some());
    });

    let ragged = "ColA  ColB\nOnlyOneValue\n";
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            let state = ReportViewerState::from_raw_text(Some("Ragged.txt".to_owned()), ragged);
            this.open_report(state, window, cx);
        });
    });
    settle(cx);
    cx.update(|window, _| {
        assert!(window.try_find("report-viewer-plain").is_some());
    });
}
