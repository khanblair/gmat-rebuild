//! The window's side of the view tools: opens a window, shows or hides the side panels,
//! and reads what the window holds. Called from `view_wiring` on the window.
//!
//! Nothing here takes keyboard focus, except the help overlay, whose focus is put back
//! afterwards. A panel that shows an approval or a question is never hidden.

use agent::{ViewAnswer, ViewKind, ViewRequest};
use gpui_kit::{App, Context, Window};
use serde_json::{Value, json};
use ui::components::{AgentTurnState, OutputTreeState, ReportViewerState, RunOutputFileKind};

use crate::output_load::ReportText;
use crate::output_wiring::CUT_NOTICE;
use crate::panels::work_area::WorkTab;
use crate::shell::{CompactSide, MainWindow};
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
            } => self.view_arrange(*left, *messages, *agent, cx),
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
            ViewKind::Plot => self.open_plot_view(target, cx),
            ViewKind::Report => self.open_report_view(target, read, window, cx),
            ViewKind::Help => self.open_help_view(target.name, window, cx),
            view => self.open_plain_view(view, target.name, cx),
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
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(name) = name {
            return Err(format!(
                "The {} view takes no name, so \"{name}\" was not used. Give a name only for plot, report and help.",
                view.name()
            ));
        }
        match view {
            ViewKind::Script => self.set_active_tab(WorkTab::Script, cx),
            ViewKind::Messages => {
                self.messages_visible = true;
                cx.notify();
            }
            ViewKind::Resources | ViewKind::Mission | ViewKind::Output => {
                self.arrange_left(true, &mut Vec::new())?;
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
        if let Some(name) = target.name {
            let found = self
                .plot_workspace()
                .update(cx, |plots, cx| plots.activate_named(name, cx));
            if !found {
                return Err(unknown_error("plot", name, &names));
            }
        }
        self.set_active_tab(WorkTab::Plot, cx);
        Ok(())
    }

    fn open_report_view(
        &mut self,
        target: OpenTarget<'_>,
        read: Option<Result<ReportText, String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(name) = target.name else {
            if self.report_viewer.is_none() {
                return Err("No report is open. Give the name of a report of the run.".to_owned());
            }
            self.set_active_tab(WorkTab::Report, cx);
            return Ok(());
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
        self.open_report(state, window, cx);
        if let Some(viewer) = self.report_viewer.clone() {
            viewer.update(cx, |viewer, cx| viewer.set_cut_notice(cut, cx));
        }
        Ok(())
    }

    /// Opens the help overlay. The overlay moves focus to its search field, so the focus
    /// that was there is put back.
    fn open_help_view(
        &mut self,
        page: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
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

    /// Shows or hides the side panels. Answers with the panels as they are now, and with
    /// each change that was refused and why.
    fn view_arrange(
        &mut self,
        left: Option<bool>,
        messages: Option<bool>,
        agent: Option<bool>,
        cx: &mut Context<Self>,
    ) -> ViewAnswer {
        let mut notes = Vec::new();
        let mut refused = Vec::new();
        if let Some(show) = left
            && let Err(why) = self.arrange_left(show, &mut notes)
        {
            refused.push(format!("left: {why}"));
        }
        if let Some(show) = messages {
            self.messages_visible = show;
        }
        if let Some(show) = agent {
            if !show && self.agent_needs_user() {
                refused.push(
                    "agent: the panel shows an approval or a question, so it stays open".to_owned(),
                );
            } else {
                self.arrange_agent(show, &mut notes);
            }
        }
        cx.notify();
        Ok(json!({
            "panels": {
                "left": self.left_panel_open(),
                "messages": self.messages_visible(),
                "agent": self.agent_panel_open(),
            },
            "notes": notes,
            "refused": refused,
        }))
    }

    /// Shows or hides the left panel. In the compact tier only one side panel is open, so
    /// showing it closes the agent panel, unless the agent panel shows a question.
    fn arrange_left(&mut self, show: bool, notes: &mut Vec<String>) -> Result<(), String> {
        if !self.is_compact() {
            self.left_visible = show;
            return Ok(());
        }
        if !show {
            if self.compact_side == CompactSide::Left {
                self.compact_side = CompactSide::None;
            }
            return Ok(());
        }
        if self.compact_side == CompactSide::Agent {
            if self.agent_needs_user() {
                return Err(
                    "the agent panel shows an approval or a question, so it stays open".to_owned(),
                );
            }
            notes.push(
                "The agent panel closed. A narrow window shows one side panel at a time."
                    .to_owned(),
            );
        }
        self.compact_side = CompactSide::Left;
        Ok(())
    }

    /// Shows or hides the agent panel. Hiding it is refused by the caller while it shows
    /// an approval or a question.
    fn arrange_agent(&mut self, show: bool, notes: &mut Vec<String>) {
        if !self.is_compact() {
            self.agent_visible = show;
            return;
        }
        if show {
            if self.compact_side == CompactSide::Left {
                notes.push(
                    "The left panel closed. A narrow window shows one side panel at a time."
                        .to_owned(),
                );
            }
            self.compact_side = CompactSide::Agent;
        } else if self.compact_side == CompactSide::Agent {
            self.compact_side = CompactSide::None;
        }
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
        let open_view = match self.active_tab {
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
        let plots = self
            .plot_workspace()
            .read(cx)
            .snapshots()
            .into_iter()
            .map(|(summary, stats)| PlotFacts { summary, stats })
            .collect();
        let report = self
            .report_viewer
            .as_ref()
            .map(|viewer| report_facts(viewer.read(cx)));
        SnapshotFacts {
            window,
            run,
            plots,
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
