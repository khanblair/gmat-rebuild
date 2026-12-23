//! Resource tree: the mission's resources in GMAT's groups, with add, clone, rename and delete.
//! Add is on the section header's "+"; the other commands are in row menus, the Edit menu and keys.
//! The tree only asks its caller (through `ResourceTreeEvent`); the caller changes the script and
//! then sets new data. Rows and name rules live in `resource_tree_model.rs`.

use std::{
    collections::{BTreeSet, HashMap},
    ops::Range,
    rc::Rc,
};

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable as _,
    InteractiveElement, IntoElement, ParentElement, Render, Role, ScrollStrategy,
    StatefulInteractiveElement as _, Styled, Subscription, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Theme, VirtualListScrollHandle,
        input::{Input, InputEvent, InputState},
        v_flex, v_virtual_list,
    },
    div, px, size,
};

use crate::{
    components::{
        add_list::AddListScroll,
        panel_placeholder,
        resource_tree_menu::with_row_menu,
        resource_tree_model::{
            NameError, ResourceGroup, ResourceItem, ResourceRow, ResourceTreeEvent, check_name,
            flatten_rows,
        },
        resource_tree_rows::{group_row_content, item_row_content, row_label},
    },
    tokens::{ROW_HEIGHT, SPACE_2},
};

/// An open rename. The input shows the name being edited.
pub(super) struct RenameEdit {
    pub(super) original: String,
    pub(super) input: Entity<InputState>,
    pub(super) error: Option<NameError>,
    pub(super) _sub: Subscription,
}

/// Virtualized, keyboard-navigable tree of mission resources.
pub struct ResourceTree {
    pub(super) resources: Vec<ResourceItem>,
    /// Types the user can add, per group, as the caller gave them.
    pub(super) addable: Vec<(ResourceGroup, Vec<String>)>,
    pub(super) collapsed: BTreeSet<ResourceGroup>,
    pub(super) rows: Vec<ResourceRow>,
    pub(super) query: String,
    /// False when the caller draws the search for this tree, as the sidebar does.
    pub(super) search_shown: bool,
    pub(super) selected: Option<String>,
    pub(super) focused_index: Option<usize>,
    pub(super) adding: bool,
    pub(super) pending_delete: Option<String>,
    pub(super) rename: Option<RenameEdit>,
    /// Set when focus should go back to the tree on the next frame, such as after a rename.
    pub(super) refocus_tree: bool,
    pub(super) rendered_rows: usize,
    pub(super) handles: HashMap<String, FocusHandle>,
    pub(super) add_scroll: AddListScroll,
    pub(super) focus_handle: FocusHandle,
    scroll_handle: VirtualListScrollHandle,
    search: Entity<InputState>,
    _search_sub: Subscription,
}

impl EventEmitter<ResourceTreeEvent> for ResourceTree {}

impl ResourceTree {
    /// Creates an empty tree. Call [`ResourceTree::set_resources`] to fill it.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search by name or type"));
        let search_sub = cx.subscribe(&search, Self::on_search_change);
        Self {
            resources: Vec::new(),
            addable: Vec::new(),
            collapsed: BTreeSet::new(),
            rows: flatten_rows(&[], &BTreeSet::new(), ""),
            query: String::new(),
            search_shown: true,
            selected: None,
            focused_index: None,
            adding: false,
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

    /// Replaces the resources and the addable types. The tree changes only through this call.
    /// A selection or delete that refers to a resource no longer there is dropped.
    pub fn set_resources(
        &mut self,
        resources: Vec<ResourceItem>,
        addable: Vec<(ResourceGroup, Vec<String>)>,
        cx: &mut Context<Self>,
    ) {
        self.resources = resources;
        self.addable = addable;
        let gone = |name: &Option<String>, resources: &[ResourceItem]| {
            name.as_ref()
                .is_some_and(|name| !resources.iter().any(|item| &item.name == name))
        };
        if gone(&self.selected, &self.resources) {
            self.selected = None;
        }
        if gone(&self.pending_delete, &self.resources) {
            self.pending_delete = None;
        }
        self.rebuild_rows();
        cx.notify();
    }

    /// The resources as the caller last set them.
    pub fn resources(&self) -> &[ResourceItem] {
        &self.resources
    }

    /// The visible rows, in order.
    pub fn rows(&self) -> &[ResourceRow] {
        &self.rows
    }

    /// The row that holds the keyboard position, if any.
    pub fn focused_row(&self) -> Option<usize> {
        self.focused_index
    }

    /// The name of the selected resource, if a resource is selected.
    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// Drops the tree's own search box. The caller draws one search for its tree, as the sidebar
    /// does. The search text still filters the rows.
    pub fn without_search_box(mut self) -> Self {
        self.search_shown = false;
        self
    }

    /// Whether the tree draws its own search box.
    pub fn search_box_shown(&self) -> bool {
        self.search_shown
    }

    /// The current search text.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// How many rows the last frame built. Rows outside the view are not built.
    pub fn rendered_row_count(&self) -> usize {
        self.rendered_rows
    }

    /// The name shown in the delete confirmation, if one is open.
    pub fn pending_delete(&self) -> Option<&str> {
        self.pending_delete.as_deref()
    }

    /// Whether the add-type list is open.
    pub fn is_adding(&self) -> bool {
        self.adding
    }

    /// The error of the open rename, if any.
    pub fn rename_error(&self) -> Option<NameError> {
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

    /// Expands or collapses a group heading.
    pub fn toggle_group(&mut self, group: ResourceGroup, cx: &mut Context<Self>) {
        if !self.collapsed.remove(&group) {
            self.collapsed.insert(group);
        }
        self.rebuild_rows();
        cx.notify();
    }

    /// Selects a resource by name and tells the caller.
    pub fn select(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.resources.iter().any(|item| item.name == name) {
            self.selected = Some(name.to_owned());
            cx.emit(ResourceTreeEvent::Select {
                name: name.to_owned(),
            });
            cx.notify();
        }
    }

    pub(super) fn on_search_change(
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
        self.rows = flatten_rows(&self.resources, &self.collapsed, &self.query);
        if self.rows.is_empty() {
            self.focused_index = None;
        } else if let Some(index) = self.focused_index {
            self.focused_index = Some(index.min(self.rows.len() - 1));
        }
    }

    /// Moves the keyboard position to a row. A resource row also selects its resource.
    pub(super) fn move_focus(&mut self, next: usize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let clamped = next.min(self.rows.len() - 1);
        self.focused_index = Some(clamped);
        self.scroll_handle
            .scroll_to_item(clamped, ScrollStrategy::Top);
        if let ResourceRow::Item { index, .. } = self.rows[clamped] {
            let name = self.resources[index].name.clone();
            self.select(&name, cx);
        } else {
            cx.notify();
        }
    }

    /// Row activation: a group toggles, a resource is selected.
    pub(super) fn activate_row(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(index).cloned() else {
            return;
        };
        self.focused_index = Some(index);
        match row {
            ResourceRow::Group { group, .. } => self.toggle_group(group, cx),
            ResourceRow::Item { index, .. } => {
                let name = self.resources[index].name.clone();
                self.select(&name, cx);
            }
        }
    }

    /// A handle for a button, made once and kept, so Tab order and focus survive redraws.
    pub(super) fn handle(&mut self, key: &str, cx: &mut Context<Self>) -> FocusHandle {
        self.handles
            .entry(key.to_owned())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    fn render_list(&mut self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let item_sizes = Rc::new(
            self.rows
                .iter()
                .map(|_| size(px(0.0), px(ROW_HEIGHT)))
                .collect::<Vec<_>>(),
        );
        let entity = cx.entity().clone();
        let focus_handle = self.focus_handle.clone();
        let scroll_handle = self.scroll_handle.clone();
        div()
            .id("resource-tree")
            .test_support()
            .role(Role::Tree)
            .aria_label("Mission resources")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .track_focus(&focus_handle)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_action(cx.listener(Self::edit_add))
            .on_action(cx.listener(Self::edit_clone))
            .on_action(cx.listener(Self::edit_rename))
            .on_action(cx.listener(Self::edit_delete))
            .child(
                v_virtual_list(entity, "resource-tree-list", item_sizes, Self::render_rows)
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
        self.rendered_rows = range.len();
        let tree_focused = self.focus_handle.is_focused(window);
        let mut out = Vec::with_capacity(range.len());
        for ix in range {
            let Some(row) = self.rows.get(ix).cloned() else {
                continue;
            };
            let focused = tree_focused && self.focused_index == Some(ix);
            out.push(self.render_row(ix, &row, focused, cx));
        }
        out
    }

    /// The inside of a row. A resource being renamed shows its name box instead of its label.
    fn row_content(&self, row: &ResourceRow, theme: &Theme) -> AnyElement {
        let editing = match (row, &self.rename) {
            (ResourceRow::Item { index, .. }, Some(edit))
                if self.resources[*index].name == edit.original =>
            {
                Some(edit.input.clone())
            }
            _ => None,
        };
        match (row, editing) {
            (_, Some(input)) => Input::new(&input)
                .aria_label("New name for the resource")
                .w_full()
                .min_w_0()
                .into_any_element(),
            (
                ResourceRow::Group {
                    group,
                    count,
                    expanded,
                },
                None,
            ) => group_row_content(*group, *count, *expanded, theme).into_any_element(),
            (ResourceRow::Item { index, .. }, None) => {
                item_row_content(&self.resources[*index], theme).into_any_element()
            }
        }
    }

    /// One row: its content, its selection and focus ring, and a click that activates it.
    fn render_row(
        &mut self,
        ix: usize,
        row: &ResourceRow,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let is_selected = match row {
            ResourceRow::Item { index, .. } => {
                self.selected.as_deref() == Some(self.resources[*index].name.as_str())
            }
            ResourceRow::Group { .. } => false,
        };
        let label = row_label(row, &self.resources);
        let content = self.row_content(row, &theme);
        let bg = if is_selected {
            theme.list_active
        } else {
            theme.sidebar
        };
        let border = if focused { theme.ring } else { theme.sidebar };
        let weak = cx.entity().downgrade();
        let row = div()
            .id(gpui_kit::ElementId::Name(
                format!("resource-row-{ix}").into(),
            ))
            .test_support()
            .role(Role::TreeItem)
            .aria_label(label)
            .w_full()
            .h(px(ROW_HEIGHT))
            .px(px(SPACE_2))
            .flex()
            .items_center()
            .bg(bg)
            .border_2()
            .border_color(border)
            .hover(|style| style.bg(theme.list_hover))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                let _ = weak.update(cx, |this, cx| this.activate_row(ix, cx));
            })
            .child(content);
        with_row_menu(row, ix, cx)
    }

    /// Checks `text` as the new name and, when it passes, tells the caller. A refused name keeps
    /// the edit open with the reason.
    pub fn commit_rename(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(edit) = self.rename.as_ref() else {
            return;
        };
        let original = edit.original.clone();
        match check_name(text, &self.resources, Some(&original)) {
            Ok(new_name) => {
                if new_name != original {
                    cx.emit(ResourceTreeEvent::Rename {
                        name: original,
                        new_name,
                    });
                }
                self.rename = None;
                self.refocus_tree = true;
            }
            Err(error) => {
                if let Some(edit) = self.rename.as_mut() {
                    edit.error = Some(error);
                }
            }
        }
        cx.notify();
    }
}

impl Render for ResourceTree {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.refocus_tree) {
            self.focus_handle.focus(window, cx);
        }
        let body = if self.resources.is_empty() {
            div()
                .id("resource-tree-empty")
                .test_support()
                .aria_label("No resources yet")
                .size_full()
                .child(panel_placeholder(
                    gpui_kit::assets::IconName::Satellite,
                    "No resources yet",
                    "Use the + on the Resources header to create one. GMAT resources appear here, grouped as GMAT groups them.",
                    cx,
                ))
                .into_any_element()
        } else if self.rows.is_empty() {
            div()
                .id("resource-tree-no-match")
                .test_support()
                .aria_label("No resources match the search")
                .size_full()
                .child(panel_placeholder(
                    gpui_kit::assets::IconName::Search,
                    "No matches",
                    "No resource name or type contains this search.",
                    cx,
                ))
                .into_any_element()
        } else {
            self.render_list(cx)
        };
        let status = self.render_status(cx);
        self.add_scroll.reveal_focused(window);
        let column = v_flex().size_full().min_h_0().min_w_0().gap(px(SPACE_2));
        let column = if self.search_shown {
            column.child(Input::new(&self.search).aria_label("Search resources by name or type"))
        } else {
            column
        };
        column.children(status).child(body)
    }
}
