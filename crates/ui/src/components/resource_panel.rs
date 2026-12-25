//! Property page for one GMAT resource: a search box, a virtualized field list and Apply,
//! Revert and Show script. The page is built from the engine's field list.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    rc::Rc,
};

use gpui_kit::{
    AnyElement, AppContext as _, Context, ElementId, Entity, EventEmitter, FocusHandle,
    Focusable as _, InteractiveElement, IntoElement, ParentElement, Pixels, Render, ScrollStrategy,
    Size, StatefulInteractiveElement as _, Styled, Subscription, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Theme, VirtualListScrollHandle,
        input::{Input, InputEvent, InputState},
        v_flex, v_virtual_list,
    },
    div, px, size,
};

use crate::{
    components::{
        field_row::{FieldRowProps, field_row, group_header},
        resource_form_model::{Control, FieldChange, FormRow, ResourceForm},
    },
    tokens::{CONTROL_HEIGHT, SPACE_2, TYPE_DENSE_SIZE},
};

mod chrome;
mod controls;
mod load_state;
mod number_check;
mod sections;
mod truncation;

/// Widest the page's content gets, and the space left and right of it.
const FORM_WIDTH: f32 = 720.0;
const FORM_PAD: f32 = 24.0;

/// Slot used in the option focus map for a read-only value. Choice buttons use their option index.
const READ_ONLY_SLOT: usize = usize::MAX;

/// What the page tells its caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourcePanelEvent {
    /// The user pressed Apply. Only the changed fields are sent.
    Apply {
        resource: String,
        changes: Vec<FieldChange>,
    },
    /// The user asked to see the script text of this resource.
    ShowScript { resource: String },
}

/// One field's text input and the subscription that writes its edits back to the model.
struct FieldInput {
    state: Entity<InputState>,
    _sub: Subscription,
}

/// Property page for one resource.
pub struct ResourcePanel {
    form: ResourceForm,
    search: Entity<InputState>,
    _search_sub: Subscription,
    inputs: HashMap<usize, FieldInput>,
    option_focus: HashMap<(usize, usize), FocusHandle>,
    section_focus: HashMap<usize, FocusHandle>,
    apply_focus: FocusHandle,
    revert_focus: FocusHandle,
    script_focus: FocusHandle,
    scroll: VirtualListScrollHandle,
    /// Indices of the fields whose rows have been built. A row built again in a later frame counts once.
    built_fields: HashSet<usize>,
    cut_values: HashSet<String>,
    fields_truncated: bool,
    /// The script line that creates the resource.
    created_line: Option<usize>,
    /// A remark about the last write, shown under the header.
    note: Option<String>,
    /// The engine's message when the last read failed. The page shows it and no fields.
    load_error: Option<String>,
    /// Messages of field writes that failed before a read failed. Shown under the read error.
    load_notes: Vec<String>,
    /// Set when a search was dropped to show an error, so the search box must be emptied.
    clear_search: bool,
    /// The caller is writing the typed values. Nothing may change them until it says so.
    busy: bool,
}

impl EventEmitter<ResourcePanelEvent> for ResourcePanel {}

impl ResourcePanel {
    /// Creates an empty page in the loading state. Call [`ResourcePanel::set_form`] to fill it.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search fields by name"));
        let search_sub = cx.subscribe(&search, Self::on_search_change);
        Self {
            form: ResourceForm::loading("", ""),
            search,
            _search_sub: search_sub,
            inputs: HashMap::new(),
            option_focus: HashMap::new(),
            section_focus: HashMap::new(),
            apply_focus: cx.focus_handle().tab_stop(true),
            revert_focus: cx.focus_handle().tab_stop(true),
            script_focus: cx.focus_handle().tab_stop(true),
            scroll: VirtualListScrollHandle::new(),
            built_fields: HashSet::new(),
            cut_values: HashSet::new(),
            fields_truncated: false,
            created_line: None,
            note: None,
            load_error: None,
            load_notes: Vec::new(),
            clear_search: false,
            busy: false,
        }
    }

    /// The page's state.
    #[must_use]
    pub const fn form(&self) -> &ResourceForm {
        &self.form
    }

    /// Replaces the page with a new state, such as the loaded fields or a reloaded resource.
    pub fn set_form(&mut self, form: ResourceForm, window: &mut Window, cx: &mut Context<Self>) {
        // Another resource starts at its first row. A reload of the same one stays put.
        if form.resource() != self.form.resource() {
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        self.form = form;
        self.built_fields.clear();
        self.inputs.clear();
        self.option_focus.clear();
        self.cut_values.clear();
        self.fields_truncated = false;
        self.created_line = None;
        self.note = None;
        self.load_error = None;
        self.load_notes.clear();
        self.search
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    /// Locks the fields, Revert and Apply while the caller writes the typed values. A new form
    /// keeps the lock, so only this call lifts it.
    pub fn set_busy(&mut self, busy: bool, cx: &mut Context<Self>) {
        self.busy = busy;
        cx.notify();
    }

    /// True while the fields are locked for a write.
    #[must_use]
    pub const fn is_busy(&self) -> bool {
        self.busy
    }

    /// Sets the script line that creates the resource, shown under its name.
    pub fn set_created_line(&mut self, line: Option<usize>, cx: &mut Context<Self>) {
        self.created_line = line;
        cx.notify();
    }

    /// Sets the remark about the last write, or clears it.
    pub fn set_note(&mut self, note: Option<String>, cx: &mut Context<Self>) {
        self.note = note;
        cx.notify();
    }

    /// Replaces every engine message. Each pair is a field's exact name and the engine's text.
    /// Names that match no field are ignored.
    pub fn set_errors(&mut self, errors: &[(String, String)], cx: &mut Context<Self>) {
        self.form.clear_errors();
        for (name, message) in errors {
            self.form.set_error(name, Some(message.clone()));
        }
        if let Some((name, _)) = errors.first() {
            self.scroll_to_field(name);
        }
        cx.notify();
    }

    /// Brings a field's row into view, with the message under it.
    fn scroll_to_field(&mut self, name: &str) {
        let searched = !self.form.query().is_empty();
        self.form.reveal(name);
        self.clear_search = searched && self.form.query().is_empty();
        let index = self.form.index_of(name);
        let row = self
            .form
            .rows()
            .into_iter()
            .position(|row| index.is_some_and(|index| row == FormRow::Field(index)));
        if let Some(row) = row {
            // Any strategy but Center moves the list just far enough to show the whole row.
            self.scroll.scroll_to_item(row, ScrollStrategy::Top);
        }
    }

    /// Sets a field's value as if the user had typed it. An unknown index is ignored, and so is
    /// every value while the fields are locked.
    pub fn set_field_text(&mut self, index: usize, text: &str, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.form.set_value(index, text);
        cx.notify();
    }

    /// Restores every field to the script's value and refreshes the text inputs.
    pub fn revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.form.revert();
        for (index, input) in &self.inputs {
            let text = self
                .form
                .field(*index)
                .map(|field| field.value().to_owned())
                .unwrap_or_default();
            input
                .state
                .update(cx, |state, cx| state.set_value(text, window, cx));
        }
        cx.notify();
    }

    /// Sends the changed fields to the caller. Does nothing while loading, while locked or when
    /// nothing changed.
    pub fn apply(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.form.is_loading() || self.form.modified_count() == 0 {
            return;
        }
        let refused = number_check::not_numbers(&self.form);
        if !refused.is_empty() {
            self.set_errors(&refused, cx);
            return;
        }
        cx.emit(ResourcePanelEvent::Apply {
            resource: self.form.resource().to_owned(),
            changes: self.form.changes(),
        });
    }

    /// Asks the caller to show the script text of this resource.
    pub fn show_script(&mut self, cx: &mut Context<Self>) {
        cx.emit(ResourcePanelEvent::ShowScript {
            resource: self.form.resource().to_owned(),
        });
    }

    /// Number of distinct field rows built since the page was set. Only rows on screen are built.
    #[must_use]
    pub fn built_rows(&self) -> usize {
        self.built_fields.len()
    }

    /// Focus handle of the search box.
    #[must_use]
    pub fn search_focus(&self, cx: &gpui_kit::App) -> FocusHandle {
        self.search.read(cx).focus_handle(cx)
    }

    /// Focus handle of a built text field's input. None while the row is not built.
    #[must_use]
    pub fn field_focus(&self, index: usize, cx: &gpui_kit::App) -> Option<FocusHandle> {
        self.inputs
            .get(&index)
            .map(|input| input.state.read(cx).focus_handle(cx))
    }

    /// Focus handle of a choice button or of a read-only value. `option` is the button's index in
    /// the field's allowed list; pass `None` for a read-only value. None while the row is not built.
    #[must_use]
    pub fn option_focus(&self, index: usize, option: Option<usize>) -> Option<&FocusHandle> {
        self.option_focus
            .get(&(index, option.unwrap_or(READ_ONLY_SLOT)))
    }

    #[must_use]
    pub const fn apply_focus(&self) -> &FocusHandle {
        &self.apply_focus
    }

    #[must_use]
    pub const fn revert_focus(&self) -> &FocusHandle {
        &self.revert_focus
    }

    #[must_use]
    pub const fn script_focus(&self) -> &FocusHandle {
        &self.script_focus
    }

    fn on_search_change(
        &mut self,
        search: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            let text = search.read(cx).value().to_string();
            self.form.set_query(&text);
            cx.notify();
        }
    }

    fn on_field_change(
        &mut self,
        index: usize,
        input: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            let text = input.read(cx).value().to_string();
            self.set_field_text(index, &text, cx);
        }
    }

    /// Builds the rows for the range on screen. Called by the virtual list.
    fn render_rows(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let rows = self.form.rows();
        let theme = cx.theme().clone();
        let mut out = Vec::with_capacity(range.len());
        for ix in range {
            let Some(row) = rows.get(ix).copied() else {
                continue;
            };
            let element = match row {
                FormRow::Group(group) => group_header(group.title(), &theme).into_any_element(),
                FormRow::Section(section) => self.render_section(section, &theme, cx),
                FormRow::Field(index) => self.render_field(index, &theme, window, cx),
            };
            out.push(element);
        }
        out
    }

    fn render_field(
        &mut self,
        index: usize,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.built_fields.insert(index);
        let Some(field) = self.form.field(index).cloned() else {
            return div().into_any_element();
        };
        let control = match field.control() {
            Control::ReadOnly => self.read_only_control(index, &field, theme, cx),
            Control::Choice => self.choice_control(index, &field, cx),
            Control::Text => self.text_control(index, &field, window, cx),
        };
        let spec = field.spec();
        let row = field_row(
            FieldRowProps {
                label: field.label(),
                name: field.name().to_owned(),
                script_name: format!("{}.{}", self.form.resource(), field.name()),
                unit: spec.unit.clone(),
                edited: field.is_modified(),
                read_only: spec.read_only,
                error: field.error().map(str::to_owned),
                control,
            },
            theme,
        );
        div()
            .id(ElementId::Name(format!("resource-row-{index}").into()))
            .test_support()
            .w_full()
            .child(row)
            .into_any_element()
    }

    fn render_search(&self) -> Input {
        Input::new(&self.search)
            .aria_label("Search fields by name")
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .h(px(CONTROL_HEIGHT))
            .text_size(px(TYPE_DENSE_SIZE))
    }

    fn render_list(&mut self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.form.rows();
        if rows.is_empty() {
            let text = format!("No field matches \"{}\".", self.form.query());
            return self.render_message(text, theme).into_any_element();
        }
        let item_sizes = Rc::new(
            rows.iter()
                .map(|row| size(px(0.0), px(self.row_height(*row))))
                .collect::<Vec<Size<Pixels>>>(),
        );
        let entity = cx.entity().clone();
        v_virtual_list(entity, "resource-field-rows", item_sizes, Self::render_rows)
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .w_full()
            .into_any_element()
    }

    fn render_body(&mut self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if self.form.is_loading() {
            return self.render_loading(theme);
        }
        if let Some(message) = &self.load_error {
            return self.render_load_error(message, theme);
        }
        if self.form.fields().is_empty() {
            let text = "This type has no fields the engine can show.".to_owned();
            return self.render_message(text, theme).into_any_element();
        }
        let search = self.render_search().bg(theme.background);
        let list = self.render_list(theme, cx);
        v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .gap(px(SPACE_2))
            .px(px(FORM_PAD))
            .pb(px(SPACE_2))
            .child(search)
            .children(self.fields_truncated.then(|| self.fields_limit_note(theme)))
            .child(list)
            .into_any_element()
    }
}

impl Render for ResourcePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.clear_search) {
            self.search
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        let theme = cx.theme().clone();
        let header = self.render_header(&theme, cx);
        let body = self.render_body(&theme, cx);

        v_flex()
            .id("resource-panel")
            .test_support()
            .aria_label(format!("Properties of {}", self.form.resource()))
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(theme.background)
            .child(
                v_flex()
                    .size_full()
                    .max_w(px(FORM_WIDTH))
                    .min_w_0()
                    .min_h_0()
                    .child(header)
                    .children(self.render_note(&theme))
                    .child(div().flex_1().min_h_0().min_w_0().w_full().child(body)),
            )
    }
}
