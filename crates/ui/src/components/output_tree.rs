//! Output tree showing mission runs (newest first), their outcomes, and files.

use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

use gpui_kit::{
    Context, EventEmitter, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, Length,
    ParentElement, Render, Role, ScrollStrategy, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, Window,
    component::{ActiveTheme as _, VirtualListScrollHandle, v_virtual_list},
    div, px, relative, size,
};

use crate::components::{
    output_model::{
        OutputSelection, OutputTreeEvent, OutputTreeRow, OutputTreeState, RunOutcome,
        RunOutputFileKind, RunPlot, flatten_matching_keeping, flatten_output_rows, logs_key,
    },
    output_rows::{render_empty_state, render_error_state, render_loading_state},
};

/// Virtualized, keyboard-navigable tree of mission runs and their outputs.
pub struct OutputTree {
    pub(super) state: OutputTreeState,
    pub(super) expanded_runs: BTreeSet<String>,
    /// The sidebar search text. Blank shows every run and file.
    pub(super) query: String,
    /// The tree is as tall as its rows, inside a list the caller scrolls, and each run has a
    /// record row.
    pub(super) embedded: bool,
    /// The keyboard moved, so the row it is on must be scrolled into view.
    pub(super) reveal: bool,
    /// Each run's solver miss by iteration.
    pub(super) sparklines: BTreeMap<String, Vec<f64>>,
    /// Each run's plots, by run id.
    pub(super) plots: BTreeMap<String, Vec<RunPlot>>,
    /// The open mission's path, as runs name it.
    pub(super) mission: Option<String>,
    pub(super) rows: Vec<OutputTreeRow>,
    pub(super) selected: Option<OutputSelection>,
    pub(super) lit: Option<Option<OutputSelection>>,
    pub(super) focused_index: Option<usize>,
    pub(super) focus_handle: FocusHandle,
    pub(super) scroll_handle: VirtualListScrollHandle,
}

impl EventEmitter<OutputTreeEvent> for OutputTree {}

impl OutputTree {
    /// Creates an `OutputTree` from plain run state.
    pub fn new(state: OutputTreeState, cx: &mut Context<Self>) -> Self {
        let mut tree = Self {
            state: OutputTreeState::Empty,
            expanded_runs: BTreeSet::new(),
            query: String::new(),
            embedded: false,
            reveal: false,
            sparklines: BTreeMap::new(),
            plots: BTreeMap::new(),
            mission: None,
            rows: Vec::new(),
            selected: None,
            lit: None,
            focused_index: None,
            focus_handle: cx.focus_handle().tab_stop(true),
            scroll_handle: VirtualListScrollHandle::new(),
        };
        tree.set_state(state, cx);
        tree
    }

    pub fn state(&self) -> &OutputTreeState {
        &self.state
    }

    pub fn selected(&self) -> Option<&OutputSelection> {
        self.selected.as_ref()
    }

    /// The current search text.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Sets the search text and keeps only the runs and files that match it.
    pub fn set_query(&mut self, text: &str, cx: &mut Context<Self>) {
        self.query = text.to_owned();
        self.rebuild_rows();
        cx.notify();
    }

    /// Makes the tree as tall as its rows, for a sidebar that scrolls all of its lists
    /// together, and adds a record row to each open run.
    pub fn embedded(mut self) -> Self {
        self.embedded = true;
        self
    }

    /// Sets each run's solver miss by iteration, drawn as a small line on its row.
    pub fn set_sparklines(&mut self, lines: BTreeMap<String, Vec<f64>>, cx: &mut Context<Self>) {
        self.sparklines = lines;
        cx.notify();
    }

    /// Sets the open mission, so that a run of another mission names it.
    pub fn set_mission(&mut self, mission: Option<String>, cx: &mut Context<Self>) {
        self.mission = mission;
        cx.notify();
    }

    /// How many runs are listed.
    pub fn run_count(&self) -> usize {
        match &self.state {
            OutputTreeState::Filled(runs) => runs.len(),
            _ => 0,
        }
    }

    /// The outcome of a listed run.
    pub fn run_outcome(&self, run_id: &str) -> Option<RunOutcome> {
        let OutputTreeState::Filled(runs) = &self.state else {
            return None;
        };
        runs.iter()
            .find(|run| run.id == run_id)
            .map(|run| run.outcome)
    }

    /// The number of a listed run, counting from 1 for the oldest one.
    pub fn run_number(&self, run_id: &str) -> Option<usize> {
        let OutputTreeState::Filled(runs) = &self.state else {
            return None;
        };
        let started = &runs.iter().find(|run| run.id == run_id)?.started_at;
        let earlier = runs
            .iter()
            .filter(|run| (&run.started_at, run.id.as_str()) < (started, run_id))
            .count();
        Some(earlier + 1)
    }

    pub fn rows(&self) -> &[OutputTreeRow] {
        &self.rows
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Replaces the displayed state and expands any runs present in `Filled`.
    pub fn set_state(&mut self, state: OutputTreeState, cx: &mut Context<Self>) {
        if let OutputTreeState::Filled(runs) = &state {
            for run in runs {
                self.expanded_runs.insert(run.id.clone());
            }
        }
        self.state = state;
        self.rebuild_rows();
        cx.notify();
    }

    /// Expands or collapses a run by ID.
    pub fn toggle_run(&mut self, run_id: &str, cx: &mut Context<Self>) {
        if !self.expanded_runs.remove(run_id) {
            self.expanded_runs.insert(run_id.to_owned());
        }
        self.rebuild_rows();
        cx.emit(OutputTreeEvent::ToggleRun {
            run_id: run_id.to_owned(),
        });
        cx.notify();
    }

    /// Folds or unfolds a run's Logs row. Nothing outside the tree reads this, so no event is
    /// emitted.
    fn toggle_logs(&mut self, run_id: &str, cx: &mut Context<Self>) {
        let key = logs_key(run_id);
        if !self.expanded_runs.remove(&key) {
            self.expanded_runs.insert(key);
        }
        self.rebuild_rows();
        cx.notify();
    }

    pub(super) fn rebuild_rows(&mut self) {
        self.rows = match &self.state {
            OutputTreeState::Filled(runs) if self.query.trim().is_empty() => {
                flatten_output_rows(runs, &self.expanded_runs)
            }
            OutputTreeState::Filled(runs) => {
                flatten_matching_keeping(runs, &self.query, |id| self.plot_matches(id))
            }
            OutputTreeState::Empty | OutputTreeState::Loading | OutputTreeState::Error(_) => {
                Vec::new()
            }
        };
        if self.embedded {
            self.add_record_rows();
        }
        self.add_plot_rows();
        if self.rows.is_empty() {
            self.focused_index = None;
        } else if let Some(idx) = self.focused_index {
            self.focused_index = Some(idx.min(self.rows.len() - 1));
        }
    }

    /// Puts a record row first under each open run.
    fn add_record_rows(&mut self) {
        let mut rows = Vec::with_capacity(self.rows.len());
        for row in self.rows.drain(..) {
            let open = match &row {
                OutputTreeRow::Run {
                    run_id, expanded, ..
                } => expanded.then(|| run_id.clone()),
                _ => None,
            };
            rows.push(row);
            rows.extend(open.map(|run_id| OutputTreeRow::Record { run_id }));
        }
        self.rows = rows;
    }

    pub(super) fn activate_row(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.rows.get(index).cloned() else {
            return;
        };
        self.focus_handle.focus(window, cx);
        self.focused_index = Some(index);
        let selection = row.selection();
        self.selected = Some(selection.clone());
        cx.emit(OutputTreeEvent::Select(selection));

        match row {
            OutputTreeRow::Run {
                run_id, file_count, ..
            } if file_count > 0 || self.embedded => self.toggle_run(&run_id, cx),
            OutputTreeRow::Record { run_id } => {
                cx.emit(OutputTreeEvent::OpenRecord { run_id });
                cx.notify();
            }
            OutputTreeRow::Plot { run_id, plot } => {
                let name = plot.name;
                cx.emit(OutputTreeEvent::OpenPlot { run_id, name });
                cx.notify();
            }
            OutputTreeRow::Logs { run_id, .. } => self.toggle_logs(&run_id, cx),
            OutputTreeRow::File {
                run_id, file_id, ..
            } => {
                cx.emit(OutputTreeEvent::OpenFile { run_id, file_id });
                cx.notify();
            }
            OutputTreeRow::Run { .. } => cx.notify(),
        }
    }

    fn move_focus(&mut self, next: usize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let clamped = next.min(self.rows.len() - 1);
        self.focused_index = Some(clamped);
        let selection = self.rows[clamped].selection();
        self.selected = Some(selection.clone());
        self.scroll_handle
            .scroll_to_item(clamped, ScrollStrategy::Top);
        self.reveal = true;
        cx.emit(OutputTreeEvent::Select(selection));
        cx.notify();
    }

    fn handle_horizontal(&mut self, expand: bool, cx: &mut Context<Self>) {
        let Some(idx) = self.focused_index else {
            return;
        };
        let Some(row) = self.rows.get(idx).cloned() else {
            return;
        };
        if expand {
            self.handle_expand(idx, &row, cx);
        } else {
            self.handle_collapse(&row, cx);
        }
    }

    fn handle_expand(&mut self, idx: usize, row: &OutputTreeRow, cx: &mut Context<Self>) {
        match row {
            OutputTreeRow::Run {
                run_id,
                file_count,
                expanded,
                ..
            } => {
                if *file_count == 0 && !self.embedded {
                    return;
                }
                if *expanded {
                    self.move_focus(idx + 1, cx);
                } else {
                    self.toggle_run(run_id, cx);
                }
            }
            OutputTreeRow::Logs {
                run_id, expanded, ..
            } => {
                if *expanded {
                    self.move_focus(idx + 1, cx);
                } else {
                    self.toggle_logs(run_id, cx);
                }
            }
            OutputTreeRow::File { .. }
            | OutputTreeRow::Record { .. }
            | OutputTreeRow::Plot { .. } => {}
        }
    }

    fn handle_collapse(&mut self, row: &OutputTreeRow, cx: &mut Context<Self>) {
        match row {
            OutputTreeRow::Run {
                run_id,
                expanded: true,
                ..
            } => self.toggle_run(run_id, cx),
            OutputTreeRow::Logs {
                run_id,
                expanded: true,
                ..
            } => self.toggle_logs(run_id, cx),
            OutputTreeRow::File { run_id, kind, .. } => {
                let in_logs = *kind == RunOutputFileKind::Log;
                if let Some(ix) = self.parent_index(run_id, in_logs) {
                    self.move_focus(ix, cx);
                }
            }
            OutputTreeRow::Record { run_id } | OutputTreeRow::Plot { run_id, .. } => {
                if let Some(ix) = self.parent_index(run_id, false) {
                    self.move_focus(ix, cx);
                }
            }
            OutputTreeRow::Run { .. } | OutputTreeRow::Logs { .. } => {}
        }
    }

    /// The row a file sits under: its run, or the run's Logs row for a log file.
    fn parent_index(&self, run_id: &str, in_logs: bool) -> Option<usize> {
        self.rows.iter().position(|entry| match entry {
            OutputTreeRow::Run { run_id: id, .. } => !in_logs && id == run_id,
            OutputTreeRow::Logs { run_id: id, .. } => in_logs && id == run_id,
            OutputTreeRow::File { .. }
            | OutputTreeRow::Record { .. }
            | OutputTreeRow::Plot { .. } => false,
        })
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let current = self.focused_index.unwrap_or(0);
        match event.keystroke.key.as_str() {
            "down" => {
                let next = if self.focused_index.is_some() {
                    current.saturating_add(1)
                } else {
                    0
                };
                self.move_focus(next, cx);
            }
            "up" => self.move_focus(current.saturating_sub(1), cx),
            "home" => self.move_focus(0, cx),
            "end" => self.move_focus(self.rows.len() - 1, cx),
            "right" => self.handle_horizontal(true, cx),
            "left" => self.handle_horizontal(false, cx),
            "enter" | "space" => self.activate_row(current, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for OutputTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ring = cx.theme().ring;
        match &self.state {
            OutputTreeState::Empty => render_empty_state(cx).into_any_element(),
            OutputTreeState::Loading => render_loading_state(cx).into_any_element(),
            OutputTreeState::Error(message) => {
                render_error_state(message.clone(), cx).into_any_element()
            }
            OutputTreeState::Filled(runs)
                if self.embedded && self.rows.is_empty() && !runs.is_empty() =>
            {
                div().into_any_element()
            }
            OutputTreeState::Filled(_) if self.rows.is_empty() => {
                render_empty_state(cx).into_any_element()
            }
            OutputTreeState::Filled(_) => {
                let heights: Vec<f32> = self.rows.iter().map(|row| self.row_px(row, cx)).collect();
                let full: f32 = heights.iter().sum();
                let item_sizes = Rc::new(
                    heights
                        .into_iter()
                        .map(|height| size(px(0.0), px(height)))
                        .collect::<Vec<_>>(),
                );
                // Inside the outline the tree is as tall as its rows. Alone it fills.
                let height: Length = if self.embedded {
                    px(full).into()
                } else {
                    relative(1.0).into()
                };
                let entity = cx.entity().clone();
                let focus_handle = self.focus_handle.clone();
                let scroll_handle = self.scroll_handle.clone();

                div()
                    .id("output-tree")
                    .test_support()
                    .role(Role::Tree)
                    .aria_label("Output runs")
                    .w_full()
                    .h(height)
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .track_focus(&focus_handle)
                    .tab_stop(true)
                    .focus_visible(move |style| style.border_2().border_color(ring))
                    .on_key_down(cx.listener(Self::on_key_down))
                    .child(
                        v_virtual_list(entity, "output-tree-list", item_sizes, Self::render_rows)
                            .track_scroll(&scroll_handle)
                            .size_full(),
                    )
                    .into_any_element()
            }
        }
    }
}
