//! Mission tree: the command sequence with branches, search, GMAT's category filter, and add,
//! insert, rename and delete. The tree only asks its caller (through `MissionTreeEvent`); the
//! caller changes the script and then sets new commands. Adding is on the section header's "+";
//! the other commands are in row menus, the Edit menu and keys. Rows and rules live in
//! `mission_tree_model.rs`; actions, controls and keys are in their own files.

use std::{
    collections::{BTreeSet, HashMap},
    ops::Range,
};

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable as _,
    InteractiveElement, IntoElement, ParentElement, Render, Role, StatefulInteractiveElement as _,
    Styled, Subscription, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, VirtualListScrollHandle,
        input::{Input, InputEvent, InputState},
        v_flex, v_virtual_list,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    components::{
        add_list::AddListScroll,
        mission_tree_menu::with_row_menu,
        mission_tree_model::{
            AddPlace, CommandNameError, MissionCommand, MissionRow, MissionTreeEvent,
            categories_of, command_at, flatten_mission_rows,
        },
        mission_tree_rows::{RowLook, end_row, row_content, row_label},
        outline_row::{outline_empty_line, outline_row_frame},
        panel_placeholder,
    },
    kit::{reveal_row, row_height},
    tokens::SPACE_2,
};

/// An open rename. The input shows the command's current name.
pub(super) struct MissionRenameEdit {
    pub(super) path: Vec<usize>,
    pub(super) input: Entity<InputState>,
    pub(super) error: Option<CommandNameError>,
    pub(super) _sub: Subscription,
}

/// Virtualized, keyboard-navigable tree of mission commands.
pub struct MissionTree {
    pub(super) commands: Vec<MissionCommand>,
    /// Command types the user can add, as the caller gave them.
    pub(super) command_types: Vec<String>,
    /// Categories of the current commands, in order of first appearance.
    pub(super) categories: Vec<String>,
    pub(super) collapsed: BTreeSet<Vec<usize>>,
    pub(super) rows: Vec<MissionRow>,
    pub(super) query: String,
    pub(super) filter: Option<String>,
    /// False when the caller draws the search and the category buttons for this tree.
    pub(super) controls_shown: bool,
    /// The tree is as tall as its rows, inside a list the caller scrolls.
    embedded: bool,
    /// The keyboard moved, so the row it is on must be scrolled into view.
    pub(super) reveal: bool,
    pub(super) selected: Option<Vec<usize>>,
    pub(super) lit: Option<Option<Vec<usize>>>,
    pub(super) focused_index: Option<usize>,
    pub(super) adding: Option<AddPlace>,
    pub(super) pending_delete: Option<Vec<usize>>,
    pub(super) rename: Option<MissionRenameEdit>,
    /// Set when focus should go back to the tree on the next frame, such as after a rename.
    pub(super) refocus_tree: bool,
    pub(super) rendered_rows: usize,
    pub(super) handles: HashMap<String, FocusHandle>,
    pub(super) add_scroll: AddListScroll,
    pub(super) focus_handle: FocusHandle,
    pub(super) scroll_handle: VirtualListScrollHandle,
    search: Entity<InputState>,
    _search_sub: Subscription,
}

impl EventEmitter<MissionTreeEvent> for MissionTree {}

impl MissionTree {
    /// Creates an empty tree. Call [`MissionTree::set_commands`] to fill it.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search commands"));
        let search_sub = cx.subscribe(&search, Self::on_search_change);
        Self {
            commands: Vec::new(),
            command_types: Vec::new(),
            categories: Vec::new(),
            collapsed: BTreeSet::new(),
            rows: flatten_mission_rows(&[], &BTreeSet::new(), "", None),
            query: String::new(),
            filter: None,
            controls_shown: true,
            embedded: false,
            reveal: false,
            selected: None,
            lit: None,
            focused_index: None,
            adding: None,
            pending_delete: None,
            rename: None,
            refocus_tree: false,
            rendered_rows: 0,
            handles: HashMap::new(),
            add_scroll: AddListScroll::default(),
            focus_handle: cx.focus_handle().tab_stop(true),
            scroll_handle: VirtualListScrollHandle::new(),
            search,
            _search_sub: search_sub,
        }
    }

    /// Replaces the commands and the command types. The tree changes only through this call.
    /// A selection, delete, filter or add place that no longer fits the commands is dropped.
    /// Collapsed branches stay collapsed by their position in the sequence.
    pub fn set_commands(
        &mut self,
        commands: Vec<MissionCommand>,
        command_types: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        self.commands = commands;
        self.command_types = command_types;
        self.categories = categories_of(&self.commands);
        let fits = |path: &Option<Vec<usize>>, commands: &[MissionCommand]| {
            path.as_ref()
                .is_none_or(|path| command_at(commands, path).is_some())
        };
        if !fits(&self.selected, &self.commands) {
            self.selected = None;
        }
        if !fits(&self.pending_delete, &self.commands) {
            self.pending_delete = None;
        }
        if self
            .filter
            .as_ref()
            .is_some_and(|filter| !self.categories.contains(filter))
        {
            self.filter = None;
        }
        let add_fits = match &self.adding {
            Some(AddPlace::InsertBefore(path) | AddPlace::InsertAfter(path)) => {
                fits(&Some(path.clone()), &self.commands)
            }
            _ => true,
        };
        if !add_fits {
            self.adding = None;
        }
        self.rebuild_rows();
        cx.notify();
    }

    /// The commands as the caller last set them.
    pub fn commands(&self) -> &[MissionCommand] {
        &self.commands
    }

    /// The visible rows, in order.
    pub fn rows(&self) -> &[MissionRow] {
        &self.rows
    }

    /// The row that holds the keyboard position, if any.
    pub fn focused_row(&self) -> Option<usize> {
        self.focused_index
    }

    /// The path of the selected command, if one is selected.
    pub fn selected(&self) -> Option<&[usize]> {
        self.selected.as_deref()
    }

    /// Drops the tree's own search box and category buttons. The caller draws them instead, as the
    /// sidebar does. The search text and the category filter still narrow the rows.
    pub fn without_controls(mut self) -> Self {
        self.controls_shown = false;
        self
    }

    /// Makes the tree as tall as its rows, for a sidebar that scrolls all of its lists
    /// together. The keyboard row is kept in view with [`crate::kit::reveal_row`].
    pub fn embedded(mut self) -> Self {
        self.embedded = true;
        self
    }

    /// Whether the tree draws its own search box and category buttons.
    pub fn controls_shown(&self) -> bool {
        self.controls_shown
    }

    /// The current search text.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The category filter, if one is set.
    pub fn filter(&self) -> Option<&str> {
        self.filter.as_deref()
    }

    /// The categories the filter can pick, in order of first appearance.
    pub fn categories(&self) -> &[String] {
        &self.categories
    }

    /// How many rows the last frame built. Rows outside the view are not built.
    pub fn rendered_row_count(&self) -> usize {
        self.rendered_rows
    }

    /// The path of the command whose delete is waiting for confirmation, if any.
    pub fn pending_delete(&self) -> Option<&[usize]> {
        self.pending_delete.as_deref()
    }

    /// Which add list is open, if any.
    pub fn adding(&self) -> Option<&AddPlace> {
        self.adding.as_ref()
    }

    /// The error of the open rename, if any.
    pub fn rename_error(&self) -> Option<CommandNameError> {
        self.rename.as_ref().and_then(|edit| edit.error)
    }

    /// Whether a rename is open.
    pub fn is_renaming(&self) -> bool {
        self.rename.is_some()
    }

    /// Focus handle of the search box.
    pub fn search_focus(&self, cx: &gpui_kit::App) -> FocusHandle {
        self.search.read(cx).focus_handle(cx)
    }

    /// Focus handle of the tree itself.
    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Sets the search text, as typing in the search box does.
    pub fn set_query(&mut self, text: &str, cx: &mut Context<Self>) {
        self.query = text.to_owned();
        self.rebuild_rows();
        cx.notify();
    }

    /// Sets the category filter, or clears it with `None`. While a filter is set, adding a
    /// command is not allowed, as in GMAT, so an open add list is closed.
    pub fn set_filter(&mut self, category: Option<&str>, cx: &mut Context<Self>) {
        self.filter = category.map(str::to_owned);
        if self.filter.is_some() {
            self.adding = None;
        }
        self.rebuild_rows();
        cx.notify();
    }

    fn on_search_change(
        &mut self,
        search: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            let text = search.read(cx).value().to_string();
            self.set_query(&text, cx);
        }
    }

    /// Rebuilds the rows and keeps the keyboard position in range.
    pub(super) fn rebuild_rows(&mut self) {
        self.rows = flatten_mission_rows(
            &self.commands,
            &self.collapsed,
            &self.query,
            self.filter.as_deref(),
        );
        if self.rows.is_empty() {
            self.focused_index = None;
        } else if let Some(index) = self.focused_index {
            self.focused_index = Some(index.min(self.rows.len() - 1));
        }
    }

    /// A handle for a button, made once and kept, so Tab order and focus survive redraws.
    pub(super) fn handle(&mut self, key: &str, cx: &mut Context<Self>) -> FocusHandle {
        self.handles
            .entry(key.to_owned())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    fn render_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let row = row_height(cx);
        let (full, item_sizes) = self.item_sizes(row);
        let entity = cx.entity().clone();
        let focus_handle = self.focus_handle.clone();
        let scroll_handle = self.scroll_handle.clone();
        let theme = cx.theme().clone();
        div()
            .id("mission-tree")
            .test_support()
            .role(Role::Tree)
            .aria_label("Mission commands")
            .map(|list| {
                if self.embedded {
                    list.flex_none().h(px(full))
                } else {
                    list.flex_1()
                }
            })
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .track_focus(&focus_handle)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .on_action(cx.listener(Self::edit_append))
            .on_action(cx.listener(Self::edit_insert_before))
            .on_action(cx.listener(Self::edit_insert_after))
            .on_action(cx.listener(Self::edit_rename))
            .on_action(cx.listener(Self::edit_delete))
            .on_action(cx.listener(Self::edit_move_up))
            .on_action(cx.listener(Self::edit_move_down))
            .on_action(cx.listener(Self::edit_summary))
            .child(
                v_virtual_list(entity, "mission-tree-list", item_sizes, Self::render_rows)
                    .track_scroll(&scroll_handle)
                    .size_full(),
            )
            .into_any_element()
    }

    fn render_rows(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<impl IntoElement + use<>> {
        let range_len = range.len();
        self.rendered_rows = range_len;
        // The ring marks the keyboard row, so a click shows none.
        let tree_focused = self.focus_handle.is_focused(window) && window.last_input_was_keyboard();
        let mut out = Vec::with_capacity(range.len());
        for ix in range {
            let Some(row) = self.rows.get(ix).cloned() else {
                continue;
            };
            let focused = tree_focused && self.focused_index == Some(ix);
            let mut item = v_flex()
                .w_full()
                .child(self.render_row(ix, &row, focused, cx));
            for end in self.ends_under(ix) {
                item = item.child(end_row(ix, &end, cx));
            }
            out.push(item);
        }
        // The list first builds one row to measure it. That row is not drawn, so it does not
        // use up the request to reveal.
        if range_len > 1 || self.rows.len() == 1 {
            self.reveal = false;
        }
        out
    }

    /// One row: its content, its selection and focus ring, and a click that activates it.
    fn render_row(
        &mut self,
        ix: usize,
        row: &MissionRow,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_selected = self.lit() == Some(&row.path);
        let command = command_at(&self.commands, &row.path);
        let label = command.map_or_else(String::new, |command| row_label(command, row));
        let group = gpui_kit::SharedString::from(format!("mission-row-group-{ix}"));
        // The keyboard row shows its chevron without a pointer on it.
        let look = RowLook {
            query: &self.query,
            hover_group: (!focused).then(|| group.clone()),
        };
        let content = command.map_or_else(
            || div().into_any_element(),
            |command| row_content(command, row, look, cx).into_any_element(),
        );
        let reveal = (self.reveal && self.focused_index == Some(ix))
            .then(|| reveal_row(cx))
            .flatten();
        let weak = cx.entity().downgrade();
        let row = outline_row_frame(div(), is_selected, focused, cx)
            .id(gpui_kit::ElementId::Name(
                format!("mission-row-{ix}").into(),
            ))
            .test_support()
            .group(group)
            .role(Role::TreeItem)
            .aria_label(label)
            .on_click(move |_, _, cx| {
                let _ = weak.update(cx, |this, cx| this.activate_row(ix, cx));
            })
            .children(reveal)
            .child(content);
        with_row_menu(row, ix, cx)
    }
}

impl MissionTree {
    /// The rows, or the line or placeholder that says why there are none.
    fn render_tree_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.embedded && self.rows.is_empty() && !self.commands.is_empty() {
            div().into_any_element()
        } else if self.embedded && self.commands.is_empty() {
            div()
                .id("mission-tree-empty")
                .test_support()
                .aria_label("No commands yet")
                .child(outline_empty_line(
                    "No commands yet. Press + to add one.",
                    cx,
                ))
                .into_any_element()
        } else if self.commands.is_empty() {
            div()
                .id("mission-tree-empty")
                .test_support()
                .aria_label("No commands yet")
                .size_full()
                .child(panel_placeholder(
                    gpui_kit::assets::IconName::Satellite,
                    "No commands yet",
                    "Use the + on the Mission sequence header to add the first command.",
                    cx,
                ))
                .into_any_element()
        } else if self.rows.is_empty() {
            div()
                .id("mission-tree-no-match")
                .test_support()
                .aria_label("No commands match the search or filter")
                .size_full()
                .child(panel_placeholder(
                    gpui_kit::assets::IconName::Search,
                    "No matches",
                    "No command name, type or script contains this search, or the filter hides them.",
                    cx,
                ))
                .into_any_element()
        } else {
            self.render_list(cx)
        }
    }
}

impl Render for MissionTree {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.refocus_tree) {
            self.focus_handle.focus(window, cx);
        }
        let body = self.render_tree_body(cx);
        // The key handler sits on the whole view, so Escape in the rename box reaches it too.
        let status = self.render_status(cx);
        self.add_scroll.reveal_focused(window);
        let mut column = v_flex()
            .w_full()
            .when(!self.embedded, |column| column.size_full())
            .min_h_0()
            .min_w_0()
            .gap(px(SPACE_2))
            .on_key_down(cx.listener(Self::on_key_down));
        if self.controls_shown {
            column = column
                .child(
                    Input::new(&self.search).aria_label("Search commands by name, type or script"),
                )
                .child(self.render_filters(cx));
        }
        column.children(status).child(body)
    }
}
