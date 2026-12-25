//! Output tree and report viewer wiring for `MainWindow`.
//!
//! Runs and report files are listed and read on background threads. A result
//! that arrives after the mission or the selected report changed is dropped.

use std::collections::BTreeMap;

use gpui_kit::{AppContext as _, Context, Entity, Subscription, Task, Window};
use ui::components::{
    OutputTree, OutputTreeEvent, OutputTreeState, ReportViewer, ReportViewerState, RunPlot,
    RunRecord,
};

use crate::documents::DocKind;
use crate::output_load::{ReportText, list_with_lines, read_report_text};
use crate::panels::work_area::WorkTab;
use crate::report_writer::writer_of;
use crate::shell::MainWindow;
use crate::shell_documents::REPORT_KEY;

/// Shown above a report that was longer than the viewer reads.
pub(crate) const CUT_NOTICE: &str =
    "Showing the first 2 MiB of this report. The rest is not shown.";

/// Identifies a report read: the mission epoch, the read sequence, and the file name.
pub(crate) struct ReadTicket {
    pub(crate) epoch: u64,
    pub(crate) seq: u64,
    pub(crate) name: String,
}

/// Output-tree bookkeeping owned by `MainWindow`.
pub(crate) struct OutputState {
    pub(crate) list_seq: u64,
    pub(crate) read_seq: u64,
    /// The run the report in the viewer belongs to. `None` when no report is open.
    pub(crate) report_run: Option<String>,
    /// That report's file, as the runs tree names it.
    pub(crate) report_file: Option<String>,
    list_task: Option<Task<()>>,
    read_task: Option<Task<()>>,
    _tree_sub: Subscription,
}

impl OutputState {
    /// Subscribes to the tree so that opening a file row reads that report.
    pub(crate) fn new(
        tree: &Entity<OutputTree>,
        window: &mut Window,
        cx: &mut Context<MainWindow>,
    ) -> Self {
        let tree_sub = cx.subscribe_in(
            tree,
            window,
            |this, _, event: &OutputTreeEvent, window, cx| match event {
                OutputTreeEvent::OpenFile { run_id, file_id } => {
                    let (run_id, file_id) = (run_id.clone(), file_id.clone());
                    this.open_output_file(&run_id, &file_id, window, cx);
                }
                OutputTreeEvent::OpenRecord { run_id } => {
                    let run_id = run_id.clone();
                    this.open_record(&run_id, window, cx);
                }
                OutputTreeEvent::OpenPlot { run_id, name } => {
                    let (run_id, name) = (run_id.clone(), name.clone());
                    this.open_run_plot(&run_id, &name, cx);
                }
                _ => {}
            },
        );
        Self {
            list_seq: 0,
            read_seq: 0,
            report_run: None,
            report_file: None,
            list_task: None,
            read_task: None,
            _tree_sub: tree_sub,
        }
    }
}

impl MainWindow {
    /// Lists the open mission's runs and their files in the output tree.
    pub(crate) fn refresh_output(&mut self, cx: &mut Context<Self>) {
        let Some(runner) = self.runner.as_ref() else {
            return;
        };
        let epoch = runner.generation;
        let session = runner.session.clone();
        self.output.list_seq = self.output.list_seq.wrapping_add(1);
        let seq = self.output.list_seq;
        let Some(session) = session else {
            self.output.list_task = None;
            self.output_tree
                .update(cx, |tree, cx| tree.set_state(OutputTreeState::Empty, cx));
            return;
        };
        self.output_tree
            .update(cx, |tree, cx| tree.set_state(OutputTreeState::Loading, cx));
        let bg = cx.background_executor().clone();
        let task = cx.spawn(async move |this, cx| {
            let (result, lines, plots) = bg.spawn(async move { list_with_lines(&session) }).await;
            let _ = this.update(cx, |this, cx| {
                this.apply_sparklines(epoch, seq, lines, cx);
                this.apply_plot_rows(epoch, seq, plots, cx);
                this.apply_output_listing(epoch, seq, result, cx);
            });
        });
        self.output.list_task = Some(task);
    }

    /// Gives the tree the mission and the sparklines of a listing that is still current.
    fn apply_sparklines(
        &mut self,
        epoch: u64,
        seq: u64,
        lines: BTreeMap<String, Vec<f64>>,
        cx: &mut Context<Self>,
    ) {
        if !self.is_epoch_current(epoch) || self.output.list_seq != seq {
            return;
        }
        let mission = self
            .runner
            .as_ref()
            .and_then(|runner| runner.mission_relative_path().map(str::to_owned));
        self.output_tree.update(cx, |tree, cx| {
            tree.set_mission(mission, cx);
            tree.set_sparklines(lines, cx);
        });
    }

    /// Gives the tree the plot rows of a listing that is still current.
    fn apply_plot_rows(
        &mut self,
        epoch: u64,
        seq: u64,
        plots: BTreeMap<String, Vec<RunPlot>>,
        cx: &mut Context<Self>,
    ) {
        if !self.is_epoch_current(epoch) || self.output.list_seq != seq {
            return;
        }
        self.output_tree
            .update(cx, |tree, cx| tree.set_plots(plots, cx));
    }

    /// Clears the selected report and any pending read, then lists the new mission's runs.
    pub(crate) fn reset_output(&mut self, cx: &mut Context<Self>) {
        self.output.read_seq = self.output.read_seq.wrapping_add(1);
        self.output.read_task = None;
        self.report_viewer = None;
        self.output.report_run = None;
        self.output.report_file = None;
        self.reset_record();
        self.refresh_output(cx);
    }

    fn apply_output_listing(
        &mut self,
        epoch: u64,
        seq: u64,
        result: Result<Vec<RunRecord>, String>,
        cx: &mut Context<Self>,
    ) {
        if !self.is_epoch_current(epoch) || self.output.list_seq != seq {
            return;
        }
        self.output.list_task = None;
        let state = match result {
            Ok(runs) => OutputTreeState::Filled(runs),
            Err(err) => OutputTreeState::Error(err),
        };
        self.output_tree
            .update(cx, |tree, cx| tree.set_state(state, cx));
        self.label_plot_runs(cx);
        cx.notify();
    }

    /// Reads a report file in the background and shows it in the report viewer.
    pub(crate) fn open_output_file(
        &mut self,
        run_id: &str,
        file_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(runner) = self.runner.as_ref() else {
            return;
        };
        let Some(session) = runner.session.clone() else {
            return;
        };
        let epoch = runner.generation;
        self.output.read_seq = self.output.read_seq.wrapping_add(1);
        let seq = self.output.read_seq;
        let name = file_id.rsplit('/').next().unwrap_or(file_id).to_owned();
        self.output.report_run = Some(run_id.to_owned());
        self.output.report_file = Some(file_id.to_owned());
        self.open_report(
            ReportViewerState::Loading {
                name: Some(name.clone()),
            },
            window,
            cx,
        );
        let work_focus = self.work_focus().clone();
        work_focus.focus(window, cx);
        let (run_id, path) = (run_id.to_owned(), file_id.to_owned());
        let bg = cx.background_executor().clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let result = bg
                .spawn(async move { read_report_text(&session, &run_id, &path) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let ticket = ReadTicket { epoch, seq, name };
                this.apply_report_read(ticket, result, window, cx);
            });
        });
        self.output.read_task = Some(task);
    }

    pub(crate) fn apply_report_read(
        &mut self,
        ticket: ReadTicket,
        result: Result<ReportText, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ReadTicket { epoch, seq, name } = ticket;
        if !self.is_epoch_current(epoch) || self.output.read_seq != seq {
            return;
        }
        self.output.read_task = None;
        let (state, cut) = match result {
            Ok(read) => (
                ReportViewerState::from_raw_text(Some(name), &read.text),
                read.cut.then(|| CUT_NOTICE.to_owned()),
            ),
            Err(err) => (
                ReportViewerState::Missing {
                    name: Some(name),
                    detail: Some(err),
                },
                None,
            ),
        };
        self.open_report(state, window, cx);
        if let Some(viewer) = self.report_viewer.clone() {
            viewer.update(cx, |viewer, cx| viewer.set_cut_notice(cut, cx));
        }
    }

    /// Shows `state` in the report viewer and switches to the Report tab.
    pub(crate) fn open_report(
        &mut self,
        state: ReportViewerState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(viewer) = &self.report_viewer {
            viewer.update(cx, |viewer, cx| {
                viewer.set_state(state, window, cx);
            });
        } else {
            let viewer = cx.new(|cx| ReportViewer::new(state, window, cx));
            self.report_viewer = Some(viewer);
        }
        self.set_active_tab(WorkTab::Report, cx);
        self.name_report_after_run(cx);
    }

    /// Puts the run's number in the report tab's title and beside the file name. A file that no
    /// `ReportFile` of the mission writes is titled by its own name.
    fn name_report_after_run(&mut self, cx: &mut Context<Self>) {
        let number = self
            .output
            .report_run
            .as_deref()
            .and_then(|run| self.output_tree.read(cx).run_number(run));
        let (title, mut origin) = match number {
            Some(number) => (
                format!("Report, run {number}"),
                Some(format!("run {number}")),
            ),
            None => ("Report".to_owned(), None),
        };
        let writer = self.shown_report_writer(cx);
        let title = match (&writer, self.output.report_file.as_deref()) {
            (None, Some(file)) => file.rsplit('/').next().unwrap_or(file).to_owned(),
            _ => title,
        };
        if let Some(writer) = writer {
            let written = format!("written by {writer}");
            origin = Some(match origin {
                Some(run) => format!("{run}, {written}"),
                None => written,
            });
        }
        self.documents
            .set_title(DocKind::Report, REPORT_KEY, &title);
        if let Some(viewer) = &self.report_viewer {
            viewer.update(cx, |viewer, cx| viewer.set_origin(origin, cx));
        }
    }

    /// The `ReportFile` of the open mission that writes the report on display, if one does.
    fn shown_report_writer(&self, cx: &Context<Self>) -> Option<String> {
        let viewer = self.report_viewer.as_ref()?.read(cx);
        let ReportViewerState::Filled {
            name: Some(name), ..
        } = viewer.state()
        else {
            return None;
        };
        let script = self.mission_pane.read(cx).editor().read(cx).text(cx);
        writer_of(&self.resource_book.records, &script, name).map(str::to_owned)
    }
}
