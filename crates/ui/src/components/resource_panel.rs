//! Property page for one GMAT resource: a search box, a virtualized field list and Apply,
//! Revert and Show script. The page is built from the engine's field list.

use std::{collections::HashMap, ops::Range, rc::Rc};

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable as _,
    InteractiveElement, IntoElement, ParentElement, Pixels, Render, Size,
    StatefulInteractiveElement as _, Styled, Subscription, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, Theme, VirtualListScrollHandle,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        spinner::Spinner,
        v_flex, v_virtual_list,
    },
    div, px, size,
};

use crate::{
    components::{
        field_row::{FieldRowProps, GROUP_ROW_PX, field_row, field_row_height, group_header},
        resource_form_model::{Control, FieldChange, FormField, FormRow, FormStatus, ResourceForm},
    },
    tokens::{
        CONTROL_HEIGHT, SPACE_1, SPACE_2, SPACE_3, SPACE_4, TYPE_BODY_SIZE, TYPE_DENSE_SIZE,
        TYPE_LABEL_SIZE, TYPE_TITLE_SIZE,
    },
};

mod controls;
mod sections;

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
    /// The user asked for the help page of this resource's type.
    OpenHelp { type_name: String },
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
    built_rows: usize,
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
            built_rows: 0,
        }
    }

    /// The page's state.
    #[must_use]
    pub const fn form(&self) -> &ResourceForm {
        &self.form
    }

    /// Replaces the page with a new state, such as the loaded fields or a reloaded resource.
    pub fn set_form(&mut self, form: ResourceForm, window: &mut Window, cx: &mut Context<Self>) {
        self.form = form;
        self.inputs.clear();
        self.option_focus.clear();
        self.search
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    /// Replaces every engine message. Each pair is a field's exact name and the engine's text.
    /// Names that match no field are ignored.
    pub fn set_errors(&mut self, errors: &[(String, String)], cx: &mut Context<Self>) {
        self.form.clear_errors();
        for (name, message) in errors {
            self.form.set_error(name, Some(message.clone()));
        }
        cx.notify();
    }

    /// Sets a field's value as if the user had typed it. An unknown index is ignored.
    pub fn set_field_text(&mut self, index: usize, text: &str, cx: &mut Context<Self>) {
        self.form.set_value(index, text);
        cx.notify();
    }

    /// Restores every field to the script's value and refreshes the text inputs.
    pub fn revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    /// Sends the changed fields to the caller. Does nothing while loading or when nothing changed.
    pub fn apply(&mut self, cx: &mut Context<Self>) {
        if self.form.is_loading() || self.form.modified_count() == 0 {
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

    /// Number of field rows built so far. Only rows on screen are built.
    #[must_use]
    pub const fn built_rows(&self) -> usize {
        self.built_rows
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

    /// Height of one row. Group headings and field rows differ, and an engine message adds lines.
    fn row_height(&self, row: FormRow) -> f32 {
        match row {
            FormRow::Group(_) | FormRow::Section(_) => GROUP_ROW_PX,
            FormRow::Field(index) => {
                field_row_height(self.form.field(index).and_then(FormField::error))
            }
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
        self.built_rows += 1;
        let Some(field) = self.form.field(index).cloned() else {
            return div().into_any_element();
        };
        let control = match field.control() {
            Control::ReadOnly => self.read_only_control(index, &field, theme, cx),
            Control::Switch => self.switch_control(index, &field, cx),
            Control::Choice => self.choice_control(index, &field, cx),
            Control::Text => self.text_control(index, &field, window, cx),
        };
        let spec = field.spec();
        field_row(
            FieldRowProps {
                label: field.label(),
                name: field.name().to_owned(),
                unit: spec.unit.clone(),
                edited: field.is_modified(),
                read_only: spec.read_only,
                error: field.error().map(str::to_owned),
                control,
            },
            theme,
        )
        .into_any_element()
    }

    fn render_header(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let status = self.form.status();
        let status_color = match status {
            FormStatus::Invalid => theme.danger,
            FormStatus::Modified => theme.warning,
            FormStatus::Loading | FormStatus::Clean => theme.muted_foreground,
        };
        let title = if self.form.resource().is_empty() {
            "No resource".to_owned()
        } else {
            format!("{} ({})", self.form.resource(), self.form.type_name())
        };
        h_flex()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(SPACE_3))
            .px(px(SPACE_4))
            .py(px(SPACE_3))
            .bg(theme.muted)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(TYPE_TITLE_SIZE))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(theme.foreground)
                    .child(title),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(SPACE_2))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(TYPE_LABEL_SIZE))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(status_color)
                            .child(status.label()),
                    )
                    .child(
                        Button::new("resource-help")
                            .small()
                            .ghost()
                            .label("Help")
                            .accessibility_label("Open the help page for this resource type")
                            .tab_stop(true)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let type_name = this.form.type_name().to_owned();
                                cx.emit(ResourcePanelEvent::OpenHelp { type_name });
                            })),
                    ),
            )
    }

    fn render_search(&self) -> impl IntoElement + use<> {
        Input::new(&self.search)
            .aria_label("Search fields by name")
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .h(px(CONTROL_HEIGHT))
            .text_size(px(TYPE_DENSE_SIZE))
    }

    fn render_message(&self, text: String, theme: &Theme) -> impl IntoElement + use<> {
        div()
            .w_full()
            .p(px(SPACE_4))
            .whitespace_normal()
            .text_size(px(TYPE_BODY_SIZE))
            .text_color(theme.muted_foreground)
            .child(text)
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
            let text = format!("Loading {}", self.form.resource());
            return h_flex()
                .w_full()
                .p(px(SPACE_4))
                .gap(px(SPACE_2))
                .items_center()
                .text_size(px(TYPE_BODY_SIZE))
                .text_color(theme.muted_foreground)
                .child(Spinner::new().xsmall())
                .child(text)
                .into_any_element();
        }
        if self.form.fields().is_empty() {
            let text = "This type has no fields the engine can show.".to_owned();
            return self.render_message(text, theme).into_any_element();
        }
        let search = self.render_search();
        let list = self.render_list(theme, cx);
        v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .gap(px(SPACE_1))
            .p(px(SPACE_2))
            .child(search)
            .child(list)
            .into_any_element()
    }

    fn render_footer(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let loading = self.form.is_loading();
        let can_change = !loading && self.form.modified_count() > 0;
        let name = self.form.resource().to_owned();
        let apply = Button::new("resource-apply")
            .small()
            .primary()
            .label("Apply")
            .accessibility_label(format!("Apply changes to {name}"))
            .track_focus(&self.apply_focus)
            .tab_stop(true)
            .disabled(!can_change)
            .on_click(cx.listener(|this, _, _, cx| this.apply(cx)));
        let revert = Button::new("resource-revert")
            .small()
            .outline()
            .label("Revert")
            .accessibility_label(format!("Revert changes to {name}"))
            .track_focus(&self.revert_focus)
            .tab_stop(true)
            .disabled(!can_change)
            .on_click(cx.listener(|this, _, window, cx| this.revert(window, cx)));
        let script = Button::new("resource-show-script")
            .small()
            .ghost()
            .label("Show script")
            .accessibility_label(format!("Show the script for {name}"))
            .track_focus(&self.script_focus)
            .tab_stop(true)
            .disabled(loading)
            .on_click(cx.listener(|this, _, _, cx| this.show_script(cx)));

        h_flex()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(SPACE_2))
            .px(px(SPACE_4))
            .py(px(SPACE_2))
            .border_t_1()
            .border_color(theme.border)
            .child(h_flex().gap(px(SPACE_2)).child(apply).child(revert))
            .child(script)
    }
}

impl Render for ResourcePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let header = self.render_header(&theme, cx);
        let footer = self.render_footer(&theme, cx);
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
            .child(header)
            .child(div().flex_1().min_h_0().min_w_0().w_full().child(body))
            .child(footer)
    }
}
