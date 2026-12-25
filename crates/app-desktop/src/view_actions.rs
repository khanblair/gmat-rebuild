//! The window's side of the view tools: opens a window, shows or hides the side panels,
//! and reads what the window holds. Called from `view_wiring` on the window.
//!
//! Nothing here takes keyboard focus, except the help overlay, whose focus is put back
//! afterwards. A request is refused, with the reason in the answer, when it would hide
//! an approval, a question, a text field that has the keyboard, or a pending card.

use agent::{ViewAnswer, ViewKind, ViewRequest};
use gpui_kit::{App, Context, Focusable as _, Window};
use serde_json::{Value, json};
use ui::components::{AgentTurnState, OutputTreeState, ReportViewerState, RunOutputFileKind};

use crate::output_load::ReportText;
use crate::output_wiring::CUT_NOTICE;
use crate::panels::work_area::WorkTab;
use crate::shell::MainWindow;
use crate::view_facts::{phase_words, report_facts};
use crate::view_snapshot::{PlotFacts, RunFacts, SnapshotFacts, WindowFacts, snapshot_value};
use crate::view_wiring::ReportRead;

/// The parts of a view_open request, as the window reads them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OpenTarget<'a> {
    pub(crate) view: ViewKind,
    pub(crate) run_id: Option<&'a str>,
    pub(crate) name: Option<&'a str>,
}

/// The panels a view_arrange request sets. `None` leaves a panel alone.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Panels {
    pub(crate) left: Option<bool>,
    pub(crate) messages: Option<bool>,
    pub(crate) agent: Option<bool>,
}

impl MainWindow {
    /// Answers one view request. Runs on the window, in a deferred update.
    pub(crate) fn answer_view(
        &mut self,
        request: &ViewRequest,
        read: Option<Result<ReportText, String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ViewAnswer {
        match request {
            ViewRequest::Open { view, run_id, name } => {
                let target = OpenTarget {
                    view: *view,
                    run_id: run_id.as_deref(),
                    name: name.as_deref(),
                };
                self.view_open(target, read, window, cx)
            }
            ViewRequest::Arrange {
                left,
                messages,
                agent,
            } => {
                let panels = Panels {
                    left: *left,
                    messages: *messages,
                    agent: *agent,
                };
                self.view_arrange(panels, window, cx)
            }
            ViewRequest::Snapshot => Ok(self.view_snapshot_value(cx)),
        }
    }

    /// Opens one window. Answers with the window it opened, or the reason it could not.
    fn view_open(
        &mut self,
        target: OpenTarget<'_>,
        read: Option<Result<ReportText, String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ViewAnswer {
        let opened = match target.view {
            ViewKind::Plot => self.open_plot_view(target, window, cx),
            ViewKind::Report => self.open_report_view(target, read, window, cx),
            ViewKind::Help => self.open_help_view(target.name, window, cx),
            view => self.open_plain_view(view, target.name, window, cx),
        };
        opened?;
        let note = match target.view {
            ViewKind::Resources | ViewKind::Mission | ViewKind::Output => {
                Some("The left panel holds the Resources, Mission and Output sections.")
            }
            _ => None,
        };
        Ok(json!({ "opened": target.view.name(), "note": note }))
    }

    /// Opens a window that takes no name: the script, messages, or the left panel.
    fn open_plain_view(
        &mut self,
        view: ViewKind,
        name: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(name) = name {
            return Err(format!(
                "The {} view takes no name, so \"{name}\" was not used. Give a name only for plot, report and help.",
                view.name()
            ));
        }
        match view {
            ViewKind::Script => {
                self.check_tab_change(WorkTab::Script, window, cx)?;
                self.set_active_tab(WorkTab::Script, cx);
            }
            ViewKind::Messages => {
                self.messages_visible = true;
                cx.notify();
            }
            ViewKind::Resources | ViewKind::Mission | ViewKind::Output => {
                let typing = self.composer_has_keyboard(window, cx);
                self.arrange_left(true, typing, &mut Vec::new())?;
                cx.notify();
            }
            ViewKind::Plot | ViewKind::Report | ViewKind::Help => {
                return Err(format!(
                    "The {} view is opened by its own path.",
                    view.name()
                ));
            }
        }
        Ok(())
    }

    fn open_plot_view(
        &mut self,
        target: OpenTarget<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let run = self.resolve_run(target.run_id, cx)?;
        let current = self.current_run_id();
        if current.as_deref() != Some(run.as_str()) {
            return Err(format!(
                "The window keeps plots only for the open run. Run {run} is not the open run, so its plots are not shown."
            ));
        }
        let names = self.plot_workspace().read(cx).plot_names();
        if names.is_empty() {
            return Err("No plot is open. Run the mission to see its plots.".to_owned());
        }
        self.check_tab_change(WorkTab::Plot, window, cx)?;
        if let Some(name) = target.name {
            let found = self
                .plot_workspace()
                .update(cx, |plots, cx| plots.activate_named(name, cx));
            if !found {
                return Err(unknown_error("plot", name, &names));
            }
        }
        // The open run was asked for, so its plots replace an earlier run's.
        self.plot_workspace()
            .clone()
            .update(cx, |plots, cx| plots.show_current(cx));
        match target.name {
            Some(name) => self.show_plot_tab(name, cx),
            None => self.set_active_tab(WorkTab::Plot, cx),
        }
        Ok(())
    }

    fn open_report_view(
        &mut self,
        target: OpenTarget<'_>,
        read: Option<Result<ReportText, String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let run = self.resolve_run(target.run_id, cx)?;
        let Some(name) = target.name else {
            return self.show_open_report(&run, window, cx);
        };
        let Some(read) = read else {
            return Err(format!("The report \"{name}\" was not read."));
        };
        let (state, cut) = match read {
            Ok(text) => (
                ReportViewerState::from_raw_text(Some(name.to_owned()), &text.text),
                text.cut.then(|| CUT_NOTICE.to_owned()),
            ),
            Err(err) => (
                ReportViewerState::Missing {
                    name: Some(name.to_owned()),
                    detail: Some(err),
                },
                None,
            ),
        };
        self.check_tab_change(WorkTab::Report, window, cx)?;
        self.output.report_run = Some(run);
        self.open_report(state, window, cx);
        if let Some(viewer) = self.report_viewer.clone() {
            viewer.update(cx, |viewer, cx| viewer.set_cut_notice(cut, cx));
        }
        Ok(())
    }

    /// Shows the report already open, when it belongs to the run asked for. A report of
    /// another run is never shown in place of this one.
    fn show_open_report(
        &mut self,
        run: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.report_viewer.is_none() {
            return Err("No report is open. Give the name of a report of the run.".to_owned());
        }
        if self.output.report_run.as_deref() != Some(run) {
            let owner = self
                .output
                .report_run
                .clone()
                .unwrap_or_else(|| "none".to_owned());
            return Err(format!(
                "The open report belongs to run {owner}, not to run {run}. Give the name of a report of run {run}."
            ));
        }
        self.check_tab_change(WorkTab::Report, window, cx)?;
        self.set_active_tab(WorkTab::Report, cx);
        Ok(())
    }

    /// Opens the help overlay. The overlay moves focus to its search field, so the focus
    /// that was there is put back. Refused while an approval or question waits, because
    /// the overlay would cover it.
    fn open_help_view(
        &mut self,
        page: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.agent_needs_user() {
            return Err(
                "An approval or a question is waiting in the agent panel. Answer it first, then open help."
                    .to_owned(),
            );
        }
        let focused = window.focused(cx);
        match page {
            Some(page) => self.open_help_page(page, window, cx),
            None => self.open_help_index(window, cx),
        }
        if let Some(handle) = focused {
            handle.focus(window, cx);
        }
        Ok(())
    }

    /// True while the agent panel shows an approval, a question or an MCP card.
    pub(crate) fn agent_needs_user(&self) -> bool {
        self.agent.pending.is_some()
            || self.mcp.card.is_some()
            || matches!(
                self.agent.turn,
                AgentTurnState::AwaitingApproval | AgentTurnState::AwaitingAnswer
            )
    }

    /// True while the message box of the agent panel has the keyboard.
    pub(crate) fn composer_has_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.agent_panel()
            .read(cx)
            .input_state()
            .read(cx)
            .focus_handle(cx)
            .is_focused(window)
    }

    /// Refuses a tab change that would hide the text field that has the keyboard. The
    /// script editor and the resource fields live in the Script and Resource tabs.
    fn check_tab_change(&self, target: WorkTab, window: &Window, cx: &App) -> Result<(), String> {
        let text_tab = matches!(self.active_tab(), WorkTab::Script | WorkTab::Resource);
        // The work area's own handle is not a text field. Only focus on a child of it
        // (the editor or a resource field) counts as typing.
        let work_focus = self.work_focus();
        let inside = work_focus.contains_focused(window, cx) && !work_focus.is_focused(window);
        if self.active_tab() == target || !text_tab || !inside {
            return Ok(());
        }
        Err(
            "A text field in this tab has the keyboard, and the view would hide it. Move focus out of the field first."
                .to_owned(),
        )
    }

    /// The run a request is about. The run it names must be known; no name means the open run.
    fn resolve_run(&self, run_id: Option<&str>, cx: &App) -> Result<String, String> {
        let known = self.known_run_ids(cx);
        match run_id {
            Some(id) if known.iter().any(|run| run == id) => Ok(id.to_owned()),
            Some(id) => Err(unknown_error("run", id, &known)),
            None => self
                .current_run_id()
                .ok_or_else(|| "No run is open. Run the mission first.".to_owned()),
        }
    }

    /// The report a named view request needs read. `None` when no read is needed.
    pub(crate) fn report_read_for(
        &self,
        request: &ViewRequest,
        cx: &App,
    ) -> Result<Option<ReportRead>, String> {
        let ViewRequest::Open {
            view: ViewKind::Report,
            run_id,
            name: Some(name),
        } = request
        else {
            return Ok(None);
        };
        let run = self.resolve_run(run_id.as_deref(), cx)?;
        let files = self.report_files_of(&run, cx);
        let names: Vec<String> = files.iter().map(|(file, _)| file.clone()).collect();
        let Some((_, path)) = files.iter().find(|(file, _)| file == name) else {
            return Err(unknown_error("report", name, &names));
        };
        let session = self
            .runner
            .as_ref()
            .and_then(|runner| runner.session.clone())
            .ok_or_else(|| "No engine session is open, so the report cannot be read.".to_owned())?;
        Ok(Some(ReportRead {
            session,
            run_id: run,
            path: path.clone(),
        }))
    }

    /// The report files of one run in the output tree, as (name, file id).
    fn report_files_of(&self, run_id: &str, cx: &App) -> Vec<(String, String)> {
        let OutputTreeState::Filled(runs) = self.output_tree.read(cx).state() else {
            return Vec::new();
        };
        runs.iter()
            .filter(|run| run.id == run_id)
            .flat_map(|run| run.files.iter())
            .filter(|file| matches!(file.kind, RunOutputFileKind::Report))
            .map(|file| (file.name.clone(), file.id.clone()))
            .collect()
    }

    fn current_run_id(&self) -> Option<String> {
        self.runner
            .as_ref()
            .and_then(|runner| runner.active_run.as_ref())
            .map(|run| run.id.clone())
    }

    /// Every run the window knows: the listed runs, and the open run.
    fn known_run_ids(&self, cx: &App) -> Vec<String> {
        let mut ids: Vec<String> = match self.output_tree.read(cx).state() {
            OutputTreeState::Filled(runs) => runs.iter().map(|run| run.id.clone()).collect(),
            _ => Vec::new(),
        };
        if let Some(current) = self.current_run_id()
            && !ids.contains(&current)
        {
            ids.push(current);
        }
        ids
    }

    /// Reads what the window holds now, as the snapshot JSON.
    pub(crate) fn view_snapshot_value(&self, cx: &App) -> Value {
        snapshot_value(&self.snapshot_facts(cx))
    }

    fn snapshot_facts(&self, cx: &App) -> SnapshotFacts {
        let open_view = match self.active_tab() {
            WorkTab::Script => "script",
            WorkTab::Resource => "resource",
            WorkTab::Plot => "plot",
            WorkTab::Report => "report",
        };
        let window = WindowFacts {
            open_view,
            left: self.left_panel_open(),
            messages: self.messages_visible(),
            agent: self.agent_panel_open(),
        };
        let run = RunFacts {
            id: self.current_run_id(),
            outcome: phase_words(&self.run_status.phase),
            detail: self.run_status.detail.clone(),
        };
        let plot_workspace = self.plot_workspace().read(cx);
        let plots = plot_workspace
            .snapshots()
            .into_iter()
            .map(|(summary, stats)| PlotFacts { summary, stats })
            .collect();
        let plots_stale = plot_workspace.stale_reason();
        let report = self
            .report_viewer
            .as_ref()
            .map(|viewer| report_facts(viewer.read(cx), self.output.report_run.clone()));
        SnapshotFacts {
            window,
            run,
            plots,
            plots_stale,
            report,
        }
    }
}

/// Lists what a name could have been, for an unknown name.
fn unknown_error(kind: &str, asked: &str, known: &[String]) -> String {
    if known.is_empty() {
        return format!("No {kind} named \"{asked}\". There are no {kind}s to choose from yet.");
    }
    format!(
        "No {kind} named \"{asked}\". Choose one of: {}.",
        known.join(", ")
    )
}
