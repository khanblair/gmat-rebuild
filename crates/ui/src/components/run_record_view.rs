//! The record of one run: its outcome, the error that stopped it, the solver variables and goals,
//! and the saved facts. The caller makes the [`RecordSheet`]; this view draws it and reports the
//! one action on it, going to a script line.

use gpui_kit::{
    AnyElement, Context, EventEmitter, InteractiveElement as _, IntoElement, ParentElement, Render,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{ActiveTheme as _, v_flex},
    div, px,
};

use crate::components::{
    output_model::RunOutcome,
    panel_placeholder,
    run_record_parts::{render_error, render_figures, render_header, render_rows, render_solver},
};

/// What the record view shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordState {
    Loading,
    /// The message when the record could not be read.
    Missing(String),
    Filled(Box<RecordSheet>),
}

/// One run record, ready to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordSheet {
    pub outcome: RunOutcome,
    /// Such as `Run 1`.
    pub title: String,
    /// The mission and the start time.
    pub about: String,
    pub error: Option<RecordError>,
    /// The solver variables, for the large figures.
    pub figures: Vec<RecordFigure>,
    pub solvers: Vec<RecordSolver>,
    /// Label and value of the saved facts.
    pub rows: Vec<(String, String)>,
}

/// One large figure of the record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordFigure {
    pub title: String,
    pub value: String,
    pub unit: Option<&'static str>,
}

/// Why a run did not finish.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordError {
    pub title: String,
    pub messages: Vec<String>,
    /// The first script line the engine named.
    pub line: Option<usize>,
}

/// One solver's result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordSolver {
    pub name: String,
    /// The mission command that drives the solver, such as `Target`.
    pub command: Option<&'static str>,
    pub iterations: Option<u64>,
    /// The most iterations the solver may take. `None` when the app cannot read it.
    pub limit: Option<u64>,
    /// `None` when the engine gave no status, which is never shown as converged.
    pub converged: Option<bool>,
    pub goals: Vec<RecordGoal>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordGoal {
    pub name: String,
    /// The unit of the goal's values, when it is known.
    pub unit: Option<&'static str>,
    pub desired: String,
    pub achieved: String,
    /// From the script that ran. `None` when the app cannot read it.
    pub tolerance: Option<String>,
    pub status: GoalStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GoalStatus {
    Met,
    /// Outside the tolerance by this much.
    Missed(String),
    /// Off by this much, with no tolerance or solver verdict to judge it.
    Unknown(String),
}

/// What the view tells its caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunRecordEvent {
    GoToLine(usize),
}

pub struct RunRecordView {
    state: RecordState,
}

impl EventEmitter<RunRecordEvent> for RunRecordView {}

impl RunRecordView {
    pub fn new(state: RecordState) -> Self {
        Self { state }
    }

    pub fn state(&self) -> &RecordState {
        &self.state
    }

    pub fn set_state(&mut self, state: RecordState, cx: &mut Context<Self>) {
        self.state = state;
        cx.notify();
    }

    fn render_sheet(&self, sheet: &RecordSheet, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity().downgrade();
        let error = sheet.error.as_ref().map(|error| {
            let view = view.clone();
            render_error(error, cx, move |line, cx| {
                let _ = view.update(cx, |_, cx| cx.emit(RunRecordEvent::GoToLine(line)));
            })
        });
        let solvers: Vec<AnyElement> = sheet
            .solvers
            .iter()
            .enumerate()
            .map(|(at, solver)| render_solver(at, solver, cx))
            .collect();
        div()
            .id("run-record")
            .test_support()
            .aria_label(format!("{} {}", sheet.title, sheet.outcome.label()))
            .size_full()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .px(px(24.0))
                    .pt(px(18.0))
                    .pb(px(28.0))
                    .child(render_header(sheet, cx))
                    .children(error)
                    .children(render_figures(&sheet.figures, cx))
                    .children(solvers)
                    .child(render_rows(&sheet.rows, cx)),
            )
            .into_any_element()
    }
}

impl Render for RunRecordView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.clone();
        match &state {
            RecordState::Filled(sheet) => self.render_sheet(sheet, cx),
            RecordState::Loading => div()
                .id("run-record-loading")
                .test_support()
                .aria_label("Loading the run record")
                .size_full()
                .child(panel_placeholder(
                    LucideIcon::Activity,
                    "Loading the run record",
                    "Reading what the run saved.",
                    cx,
                ))
                .into_any_element(),
            RecordState::Missing(message) => div()
                .id("run-record-missing")
                .test_support()
                .aria_label(format!("Could not read the run record: {message}"))
                .size_full()
                .bg(cx.theme().background)
                .child(panel_placeholder(
                    LucideIcon::FileX,
                    "Could not read the run record",
                    message.clone(),
                    cx,
                ))
                .into_any_element(),
        }
    }
}
