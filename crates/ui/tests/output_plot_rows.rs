//! The plot rows of the runs tree: where they stand under a run, and how search treats them.

use std::collections::BTreeMap;

use gpui_kit::{AppContext as _, Entity, TestAppContext};
use ui::components::{
    OutputTree, OutputTreeRow, OutputTreeState, RunOutcome, RunOutputFile, RunOutputFileKind,
    RunPlot, RunPlotKind, RunRecord,
};

fn file(name: &str, kind: RunOutputFileKind) -> RunOutputFile {
    RunOutputFile {
        id: name.to_owned(),
        name: name.to_owned(),
        kind,
    }
}

fn tree(cx: &mut TestAppContext) -> Entity<OutputTree> {
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
    });
    let run = RunRecord {
        id: "r1".to_owned(),
        mission_name: "Transfer".to_owned(),
        started_at: "2026-01-01 10:00:00".to_owned(),
        outcome: RunOutcome::Completed,
        reason: None,
        files: vec![
            file("Final.txt", RunOutputFileKind::Report),
            file("GmatLog.txt", RunOutputFileKind::Log),
        ],
    };
    let plots = vec![RunPlot {
        name: "OrbitView1".to_owned(),
        kind: RunPlotKind::Orbit,
    }];
    let tree = cx.new(|cx| {
        let state = OutputTreeState::Filled(vec![run]);
        OutputTree::new(state, cx).embedded()
    });
    cx.update(|cx| {
        tree.update(cx, |tree, cx| {
            tree.set_plots(BTreeMap::from([("r1".to_owned(), plots)]), cx);
        });
    });
    tree
}

fn kinds(cx: &mut TestAppContext, tree: &Entity<OutputTree>) -> Vec<&'static str> {
    cx.update(|cx| {
        tree.read(cx)
            .rows()
            .iter()
            .map(|row| match row {
                OutputTreeRow::Run { .. } => "run",
                OutputTreeRow::Record { .. } => "record",
                OutputTreeRow::File { .. } => "file",
                OutputTreeRow::Plot { .. } => "plot",
                OutputTreeRow::Logs { .. } => "logs",
            })
            .collect()
    })
}

#[gpui_kit::test]
fn plot_rows_stand_after_the_record_and_reports(cx: &mut TestAppContext) {
    let tree = tree(cx);
    assert_eq!(kinds(cx, &tree), ["run", "record", "file", "plot", "logs"]);
}

#[gpui_kit::test]
fn a_search_for_a_plot_name_keeps_its_run(cx: &mut TestAppContext) {
    let tree = tree(cx);
    cx.update(|cx| tree.update(cx, |tree, cx| tree.set_query("orbit", cx)));
    assert_eq!(kinds(cx, &tree), ["run", "record", "plot"]);
}
