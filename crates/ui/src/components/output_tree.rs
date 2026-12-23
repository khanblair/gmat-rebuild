//! Output tree showing mission runs (newest first), their outcomes, and files.

use std::{collections::BTreeSet, ops::Range, rc::Rc};

use gpui_kit::{
    Context, ElementId, EventEmitter, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, Render, Role, ScrollStrategy, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, WeakEntity, Window,
    component::{
        ActiveTheme as _, Theme, VirtualListScrollHandle,
        menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
        v_virtual_list,
    },
    div, px, size,
};

use crate::{
    components::{
        output_model::{
            OutputSelection, OutputTreeEvent, OutputTreeRow, OutputTreeState, RunOutputFileKind,
            flatten_output_rows, flatten_output_rows_matching, logs_key,
        },
        output_rows::{
            render_empty_state, render_error_state, render_file_row_content, render_loading_state,
            render_logs_row_content, render_run_row_content,
        },
    },
    tokens::SPACE_2,
};

struct RowVisual<'a> {
    ix: usize,
    selected: bool,
    focused: bool,
    theme: &'a Theme,
}

/// Virtualized, keyboard-navigable tree of mission runs and their outputs.
pub struct OutputTree {
    state: OutputTreeState,
    expanded_runs: BTreeSet<String>,
    /// The sidebar search text. Blank shows every run and file.
    query: String,
    rows: Vec<OutputTreeRow>,
    selected: Option<OutputSelection>,
    focused_index: Option<usize>,
    focus_handle: FocusHandle,
    scroll_handle: VirtualListScrollHandle,
}

impl EventEmitter<OutputTreeEvent> for OutputTree {}

impl OutputTree {
    /// Creates an `OutputTree` from plain run state.
    pub fn new(state: OutputTreeState, cx: &mut Context<Self>) -> Self {
        let mut tree = Self {
            state: OutputTreeState::Empty,
            expanded_runs: BTreeSet::new(),
            query: String::new(),
            rows: Vec::new(),
            selected: None,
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

    fn rebuild_rows(&mut self) {
        self.rows = match &self.state {
            OutputTreeState::Filled(runs) if self.query.trim().is_empty() => {
                flatten_output_rows(runs, &self.expanded_runs)
            }
            OutputTreeState::Filled(runs) => flatten_output_rows_matching(runs, &self.query),
            OutputTreeState::Empty | OutputTreeState::Loading | OutputTreeState::Error(_) => {
                Vec::new()
            }
        };
        if self.rows.is_empty() {
            self.focused_index = None;
        } else if let Some(idx) = self.focused_index {
            self.focused_index = Some(idx.min(self.rows.len() - 1));
        }
    }

    fn activate_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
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
            } if file_count > 0 => self.toggle_run(&run_id, cx),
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
                if *file_count == 0 {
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
            OutputTreeRow::File { .. } => {}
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
            OutputTreeRow::Run { .. } | OutputTreeRow::Logs { .. } => {}
        }
    }

    /// The row a file sits under: its run, or the run's Logs row for a log file.
    fn parent_index(&self, run_id: &str, in_logs: bool) -> Option<usize> {
        self.rows.iter().position(|entry| match entry {
            OutputTreeRow::Run { run_id: id, .. } => !in_logs && id == run_id,
            OutputTreeRow::Logs { run_id: id, .. } => in_logs && id == run_id,
            OutputTreeRow::File { .. } => false,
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

    fn render_rows(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<impl IntoElement + use<>> {
        let tree_focused = self.focus_handle.is_focused(window);
        let theme = cx.theme().clone();
        let selected = self.selected.clone();
        let focused_index = self.focused_index;

        range
            .filter_map(|ix| {
                let row = self.rows.get(ix)?.clone();
                let style = RowVisual {
                    ix,
                    selected: selected.as_ref() == Some(&row.selection()),
                    focused: tree_focused && focused_index == Some(ix),
                    theme: &theme,
                };
                Some(self.render_row(row, style, cx))
            })
            .collect()
    }

    fn render_row(
        &self,
        row: OutputTreeRow,
        style: RowVisual<'_>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let label = row.accessibility_label();
        let height = row.height_px();
        let theme = style.theme;
        let ix = style.ix;
        let bg = if style.selected {
            theme.list_active
        } else {
            theme.sidebar
        };
        let border_color = if style.focused {
            theme.ring
        } else {
            theme.sidebar
        };
        let content = match row {
            OutputTreeRow::Run { .. } => render_run_row_content(&row, theme).into_any_element(),
            OutputTreeRow::Logs {
                count, expanded, ..
            } => render_logs_row_content(count, expanded, theme).into_any_element(),
            OutputTreeRow::File { name, kind, .. } => {
                render_file_row_content(name, kind, theme).into_any_element()
            }
        };

        let row = div()
            .id(ElementId::Name(format!("output-row-{ix}").into()))
            .test_support()
            .role(Role::TreeItem)
            .aria_label(label)
            .w_full()
            .h(px(height))
            .px(px(SPACE_2))
            .flex()
            .items_center()
            .bg(bg)
            .border_2()
            .border_color(border_color)
            .hover(|style| style.bg(theme.list_hover))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.activate_row(ix, window, cx);
            }))
            .child(content);
        let weak = cx.entity().downgrade();
        let select = weak.clone();
        row.on_mouse_down(MouseButton::Right, move |_, window, cx| {
            let _ = select.update(cx, |tree, cx| tree.select_for_menu(ix, window, cx));
        })
        .context_menu(move |menu, _, _| open_menu(menu, &weak, ix))
    }

    /// A right click selects the row and gives the tree focus. It does not open the row.
    fn select_for_menu(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_handle.focus(window, cx);
        self.focused_index = Some(index);
        if let Some(row) = self.rows.get(index) {
            let selection = row.selection();
            self.selected = Some(selection.clone());
            cx.emit(OutputTreeEvent::Select(selection));
        }
        cx.notify();
    }
}

/// The row menu: one entry, Open, which does what a click on the row does.
fn open_menu(menu: PopupMenu, weak: &WeakEntity<OutputTree>, ix: usize) -> PopupMenu {
    let weak = weak.clone();
    menu.item(PopupMenuItem::new("Open").on_click(move |_, window, cx| {
        let _ = weak.update(cx, |tree, cx| tree.activate_row(ix, window, cx));
    }))
}

impl Render for OutputTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        match &self.state {
            OutputTreeState::Empty => render_empty_state(cx).into_any_element(),
            OutputTreeState::Loading => render_loading_state(&theme).into_any_element(),
            OutputTreeState::Error(message) => {
                render_error_state(message.clone(), &theme).into_any_element()
            }
            OutputTreeState::Filled(_) if self.rows.is_empty() => {
                render_empty_state(cx).into_any_element()
            }
            OutputTreeState::Filled(_) => {
                let item_sizes = Rc::new(
                    self.rows
                        .iter()
                        .map(|row| size(px(0.0), px(row.height_px())))
                        .collect::<Vec<_>>(),
                );
                let entity = cx.entity().clone();
                let focus_handle = self.focus_handle.clone();
                let scroll_handle = self.scroll_handle.clone();

                div()
                    .id("output-tree")
                    .test_support()
                    .role(Role::Tree)
                    .aria_label("Output runs")
                    .size_full()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .track_focus(&focus_handle)
                    .tab_stop(true)
                    .focus_visible(|style| style.border_2().border_color(theme.ring))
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
