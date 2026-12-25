//! Property page for one GMAT mission command.

use std::collections::HashMap;

use gpui_kit::{
    AnyElement, AppContext as _, Context, ElementId, Entity, EventEmitter, FocusHandle,
    Focusable as _, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement as _, Styled, Subscription, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Sizable as _, Theme,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div, px,
};

use crate::{
    components::{
        command_form_model::CommandForm,
        field_row::{FieldRowProps, field_row_stacked},
        resource_form_model::{FormField, ResourceForm},
        safe_text::escape_str,
    },
    icons::Glyph,
    kit::icon_button,
    tokens::{
        CONTROL_HEIGHT, SPACE_1, SPACE_2, SPACE_3, SPACE_4, TYPE_BODY_SIZE, TYPE_DENSE_SIZE,
        TYPE_LABEL_SIZE,
    },
};

/// What a command panel tells its caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandPanelEvent {
    /// A field edit produced a new statement. The panel never writes the mission file.
    StatementChanged {
        command_type: String,
        old_statement: String,
        new_statement: String,
    },
    /// The user asked for the summary of this command.
    ShowSummary,
    /// The user closed the panel. The command stays selected, and its values stay as they are.
    Close,
}

struct FieldInput {
    state: Entity<InputState>,
    _sub: Subscription,
}

/// Editable fields for one command statement.
pub struct CommandPanel {
    command: CommandForm,
    form: ResourceForm,
    inputs: HashMap<usize, FieldInput>,
    /// Tracked on the panel's root, so a focus inside the panel can be told apart from the rest.
    focus_handle: FocusHandle,
}

impl EventEmitter<CommandPanelEvent> for CommandPanel {}

impl CommandPanel {
    /// Creates an empty panel. Call [`Self::set_command`] when a mission-tree row is selected.
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let command = CommandForm::new("Command", "");
        let form = ResourceForm::loading("", "");
        Self {
            command,
            form,
            inputs: HashMap::new(),
            // Not a Tab stop: the fields and buttons inside are, and this root draws no focus ring.
            focus_handle: cx.focus_handle(),
        }
    }

    /// Focus handle of the panel's root. A focus inside the panel is inside this handle.
    #[must_use]
    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// The type of the selected command, such as `Propagate`. `Command` when none is selected.
    #[must_use]
    pub fn command_type(&self) -> &str {
        self.command.command_type()
    }

    #[must_use]
    pub const fn command(&self) -> &CommandForm {
        &self.command
    }

    #[must_use]
    pub const fn form(&self) -> &ResourceForm {
        &self.form
    }

    /// Shows a selected command and resets the panel's field inputs.
    pub fn set_command(
        &mut self,
        command_type: impl Into<String>,
        statement: impl Into<String>,
        cx: &mut Context<Self>,
    ) {
        self.command = CommandForm::new(command_type, statement);
        let specs = self.command.field_specs();
        self.form = ResourceForm::ready(
            self.command.command_type(),
            self.command.command_type(),
            specs,
        );
        self.inputs.clear();
        cx.notify();
    }

    /// Empties the panel. No command is selected, so the panel shows its waiting text.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.command = CommandForm::new("Command", "");
        self.form = ResourceForm::loading("", "");
        self.inputs.clear();
        cx.notify();
    }

    /// Restores the original statement without emitting an event.
    pub fn revert(&mut self, cx: &mut Context<Self>) {
        self.command.revert();
        self.form = ResourceForm::ready(
            self.command.command_type(),
            self.command.command_type(),
            self.command.field_specs(),
        );
        self.inputs.clear();
        cx.notify();
    }

    /// Focus handle of a built field input.
    #[must_use]
    pub fn field_focus(&self, index: usize, cx: &gpui_kit::App) -> Option<FocusHandle> {
        self.inputs
            .get(&index)
            .map(|input| input.state.read(cx).focus_handle(cx))
    }

    fn on_field_change(
        &mut self,
        index: usize,
        input: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        let Some(field) = self.form.field(index) else {
            return;
        };
        let name = field.name().to_owned();
        let original = field.value().to_owned();
        let shown = input.read(cx).value().to_string();
        // The input shows escaped text. Text that still shows its escaped form keeps the raw value.
        let value = if shown == escape_str(&original) {
            original
        } else {
            unescape_display(&shown)
        };
        // A value that would change the statement's structure is refused and shown as an error.
        if let Some(message) = self.command.field_problem(&name, &value) {
            self.form.set_error(&name, Some(message.to_owned()));
            cx.notify();
            return;
        }
        let old_statement = self.command.statement().to_owned();
        let old_names = field_names(&self.command);
        if !self.command.set_field(&name, &value) {
            return;
        }
        let new_statement = self.command.statement().to_owned();
        let same_fields = field_names(&self.command) == old_names;
        self.form = ResourceForm::ready(
            self.command.command_type(),
            self.command.command_type(),
            self.command.field_specs(),
        );
        // Keep the inputs while the field list is unchanged, so the focused input keeps focus.
        if !same_fields {
            self.inputs.clear();
        }
        cx.emit(CommandPanelEvent::StatementChanged {
            command_type: self.command.command_type().to_owned(),
            old_statement,
            new_statement,
        });
        cx.notify();
    }

    fn text_control(
        &mut self,
        index: usize,
        field: &FormField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = if let Some(input) = self.inputs.get(&index) {
            input.state.clone()
        } else {
            let state = cx.new(|cx| InputState::new(window, cx));
            let shown = escape_str(field.value());
            state.update(cx, |input, cx| input.set_value(shown.as_str(), window, cx));
            let subscription = cx.subscribe(
                &state,
                move |this: &mut Self,
                      input: Entity<InputState>,
                      event: &InputEvent,
                      cx: &mut Context<Self>| {
                    this.on_field_change(index, input, event, cx);
                },
            );
            self.inputs.insert(
                index,
                FieldInput {
                    state: state.clone(),
                    _sub: subscription,
                },
            );
            state
        };
        div()
            .id(ElementId::Name(format!("command-field-{index}").into()))
            .test_support()
            .w_full()
            .min_w_0()
            .child(
                Input::new(&state)
                    .aria_label(format!("{} ({})", field.label(), field.name()))
                    .w_full()
                    .min_w_0()
                    .h(px(CONTROL_HEIGHT))
                    .text_size(px(TYPE_DENSE_SIZE)),
            )
            .into_any_element()
    }

    fn render_header(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let title = if self.command.command_type().is_empty() {
            "No command".to_owned()
        } else {
            format!("{} command", self.command.command_type())
        };
        let status = if self.form.is_loading() {
            "Select a command"
        } else if self.command.is_modified() {
            "Modified"
        } else {
            "No changes"
        };
        // The title and the close button keep the first line, so close stays at the top right
        // in a narrow sidebar. The state and the summary button follow below.
        v_flex()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .px(px(SPACE_3))
            .py(px(SPACE_1))
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .justify_between()
                    .gap(px(SPACE_2))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.0))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(theme.foreground)
                            .child(escape_str(&title)),
                    )
                    .child(
                        icon_button("command-close", Glyph::Close, 12.0, "Close command panel")
                            .ghost()
                            .flex_shrink_0()
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(CommandPanelEvent::Close))),
                    ),
            )
            .child(self.render_header_actions(theme, status, cx))
    }

    /// The state text and the summary button under the title.
    fn render_header_actions(
        &self,
        theme: &Theme,
        status: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let status_color = if self.command.is_modified() {
            theme.warning
        } else {
            theme.muted_foreground
        };
        h_flex()
            .w_full()
            .min_w_0()
            .items_center()
            .justify_between()
            .gap(px(SPACE_2))
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(status_color)
                    .child(status),
            )
            .child(
                Button::new("command-summary")
                    .small()
                    .ghost()
                    .label("Show summary")
                    .accessibility_label("Show the summary of this command")
                    .tab_stop(true)
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(CommandPanelEvent::ShowSummary);
                    })),
            )
    }

    fn render_body(
        &mut self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.form.is_loading() {
            return div()
                .w_full()
                .p(px(SPACE_4))
                .text_size(px(TYPE_BODY_SIZE))
                .text_color(theme.muted_foreground)
                .child("Select a command in the mission tree.")
                .into_any_element();
        }
        let fields = self.form.fields().to_vec();
        if fields.is_empty() {
            return div()
                .w_full()
                .p(px(SPACE_4))
                .text_size(px(TYPE_BODY_SIZE))
                .text_color(theme.muted_foreground)
                .child("This command has no editable fields.")
                .into_any_element();
        }
        let mut rows = v_flex().w_full().min_w_0().gap(px(SPACE_2));
        for (index, field) in fields.iter().enumerate() {
            let control = self.text_control(index, field, window, cx);
            rows = rows.child(field_row_stacked(
                FieldRowProps {
                    label: field.label(),
                    name: field.name().to_owned(),
                    script_name: field.name().to_owned(),
                    unit: None,
                    edited: field.is_modified(),
                    read_only: false,
                    error: field.error().map(str::to_owned),
                    control,
                },
                theme,
            ));
        }
        div()
            .id("command-panel-fields")
            .test_support()
            .aria_label(format!("Fields for {}", self.command.command_type()))
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .p(px(SPACE_2))
            .child(rows)
            .into_any_element()
    }
}

fn field_names(command: &CommandForm) -> Vec<String> {
    command
        .fields()
        .iter()
        .map(|field| field.name().to_owned())
        .collect()
}

/// Turns the visible text of a field back into raw statement text. It undoes the escapes that
/// `escape_str` writes: `\t`, `\r`, `\n` and `\u{XXXX}`.
fn unescape_display(shown: &str) -> String {
    let mut out = String::with_capacity(shown.len());
    let mut rest = shown;
    while let Some(pos) = rest.find('\\') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        if let Some((ch, used)) = decode_escape(rest) {
            out.push(ch);
            rest = &rest[used..];
        } else {
            out.push('\\');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

/// Decodes the escape at the start of `text`. Returns the character and the bytes it used.
fn decode_escape(text: &str) -> Option<(char, usize)> {
    let body = text.strip_prefix('\\')?;
    if let Some(hex) = body.strip_prefix("u{") {
        let close = hex.find('}')?;
        let code = u32::from_str_radix(&hex[..close], 16).ok()?;
        return Some((char::from_u32(code)?, "\\u{".len() + close + 1));
    }
    let ch = match body.chars().next()? {
        't' => '\t',
        'r' => '\r',
        'n' => '\n',
        _ => return None,
    };
    Some((ch, 2))
}

impl Render for CommandPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let focus = self.focus_handle.clone();
        let body = self.render_body(&theme, window, cx);
        v_flex()
            .id("command-panel")
            .test_support()
            .track_focus(&focus)
            .aria_label("Command properties")
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(theme.background)
            .child(self.render_header(&theme, cx))
            .child(body)
    }
}
