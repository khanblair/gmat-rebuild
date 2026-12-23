//! Command summary view: the state after the selected command, as read-only monospaced text, with
//! the coordinate system chosen from the caller's list. The caller gives the state and the list;
//! a change of coordinate system is only an event, and the caller asks the engine for a new summary.

use std::collections::HashMap;

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable as _,
    InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _,
        button::Button,
        h_flex,
        input::{Editor, EditorState},
        v_flex,
    },
    div, px,
};

use crate::{
    components::panel_placeholder,
    tokens::{SPACE_1, SPACE_2, TYPE_CODE_SIZE, TYPE_LABEL_SIZE},
};

/// What the summary view shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandSummaryState {
    /// No command is selected, so there is nothing to summarize.
    Empty,
    /// The engine is reading the state. Shown while the caller waits.
    Loading,
    /// The summary text for the selected command.
    Filled(String),
    /// The engine's message when the summary could not be read.
    Error(String),
}

/// What the view tells its caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandSummaryEvent {
    /// The user picked another coordinate system from the list.
    CoordinateSystemChanged { name: String },
}

/// Read-only summary of the state after a command, with a coordinate system picker.
pub struct CommandSummaryView {
    state: CommandSummaryState,
    coordinate_systems: Vec<String>,
    coordinate_system: Option<String>,
    editor: Entity<EditorState>,
    handles: HashMap<String, FocusHandle>,
}

impl EventEmitter<CommandSummaryEvent> for CommandSummaryView {}

impl CommandSummaryView {
    /// Creates an empty view. Call [`CommandSummaryView::set_state`] to show a summary.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| EditorState::new(window, cx).line_number(false));
        Self {
            state: CommandSummaryState::Empty,
            coordinate_systems: Vec::new(),
            coordinate_system: None,
            editor,
            handles: HashMap::new(),
        }
    }

    /// Sets what the view shows. Filled text is loaded into the read-only text area.
    pub fn set_state(
        &mut self,
        state: CommandSummaryState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let CommandSummaryState::Filled(text) = &state {
            let text = text.clone();
            self.editor.update(cx, |editor, cx| {
                editor.set_value(text, window, cx);
            });
        }
        self.state = state;
        cx.notify();
    }

    /// Sets the coordinate systems the user can pick. `selected` is kept when it is in the list;
    /// otherwise the first system is chosen. This is the caller's change, so no event is sent.
    pub fn set_coordinate_systems(
        &mut self,
        systems: Vec<String>,
        selected: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.coordinate_system = selected
            .filter(|name| systems.contains(name))
            .or_else(|| systems.first().cloned());
        self.coordinate_systems = systems;
        cx.notify();
    }

    /// What the view shows.
    pub fn state(&self) -> &CommandSummaryState {
        &self.state
    }

    /// The coordinate system in use, if the list is not empty.
    pub fn coordinate_system(&self) -> Option<&str> {
        self.coordinate_system.as_deref()
    }

    /// The coordinate systems the user can pick, as the caller gave them.
    pub fn coordinate_systems(&self) -> &[String] {
        &self.coordinate_systems
    }

    /// The text last loaded into the text area by a filled state.
    pub fn text(&self, cx: &gpui_kit::App) -> String {
        self.editor.read(cx).value().to_string()
    }

    /// Focus handle of the read-only text area.
    pub fn text_focus(&self, cx: &gpui_kit::App) -> FocusHandle {
        self.editor.read(cx).focus_handle(cx)
    }

    /// Picks a coordinate system by name. Emits an event only when the choice changes, and only
    /// for a name in the list.
    pub fn choose_coordinate_system(&mut self, name: &str, cx: &mut Context<Self>) {
        if !self.coordinate_systems.iter().any(|system| system == name)
            || self.coordinate_system.as_deref() == Some(name)
        {
            return;
        }
        self.coordinate_system = Some(name.to_owned());
        cx.emit(CommandSummaryEvent::CoordinateSystemChanged {
            name: name.to_owned(),
        });
        cx.notify();
    }

    /// A handle for a button, made once and kept, so Tab order and focus survive redraws.
    fn handle(&mut self, key: &str, cx: &mut Context<Self>) -> FocusHandle {
        self.handles
            .entry(key.to_owned())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    /// One button per coordinate system. The chosen one has a check icon. Each is a Tab stop.
    fn render_systems(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let systems = self.coordinate_systems.clone();
        let chosen = self.coordinate_system.clone();
        let weak = cx.entity().downgrade();
        let mut line = h_flex().w_full().min_w_0().flex_wrap().gap(px(SPACE_2));
        for (position, name) in systems.into_iter().enumerate() {
            let handle = self.handle(&format!("system-{position}"), cx);
            let is_chosen = chosen.as_deref() == Some(name.as_str());
            let target = name.clone();
            let weak = weak.clone();
            let button = Button::new(gpui_kit::ElementId::Name(
                format!("command-summary-system-{position}").into(),
            ))
            .small()
            .label(name.clone())
            .accessibility_label(format!("Coordinate system: {name}"))
            .track_focus(&handle)
            .tab_stop(true)
            .on_click(move |_, _, cx| {
                let target = target.clone();
                let _ = weak.update(cx, |this, cx| this.choose_coordinate_system(&target, cx));
            });
            let button = if is_chosen {
                button.outline().icon(LucideIcon::CircleCheck)
            } else {
                button.outline()
            };
            line = line.child(button);
        }
        line.into_any_element()
    }

    /// The visible label "Coordinate system" above the buttons, one per system.
    fn render_picker(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let label = div()
            .id("command-summary-system-label")
            .test_support()
            .aria_label("Coordinate system")
            .text_size(px(TYPE_LABEL_SIZE))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child("Coordinate system");
        v_flex()
            .w_full()
            .min_w_0()
            .gap(px(SPACE_1))
            .child(label)
            .child(self.render_systems(cx))
            .into_any_element()
    }

    /// The body for the current state. Filled text gets the read-only text area.
    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.state {
            CommandSummaryState::Filled(_) => div()
                .id("command-summary-text")
                .test_support()
                .aria_label("Command summary")
                .flex_1()
                .min_h_0()
                .min_w_0()
                .text_size(px(TYPE_CODE_SIZE))
                .font_family(cx.theme().mono_font_family.clone())
                .child(Editor::new(&self.editor).readonly(true))
                .into_any_element(),
            CommandSummaryState::Empty => div()
                .id("command-summary-empty")
                .test_support()
                .aria_label("No command summary yet")
                .size_full()
                .child(panel_placeholder(
                    LucideIcon::FileText,
                    "No summary yet",
                    "Select a command to see the state after it.",
                    cx,
                ))
                .into_any_element(),
            CommandSummaryState::Loading => div()
                .id("command-summary-loading")
                .test_support()
                .aria_label("Loading the command summary")
                .size_full()
                .child(panel_placeholder(
                    LucideIcon::Activity,
                    "Loading the summary",
                    "Reading the state after the selected command.",
                    cx,
                ))
                .into_any_element(),
            CommandSummaryState::Error(message) => div()
                .id("command-summary-error")
                .test_support()
                .aria_label(format!("Could not read the summary: {message}"))
                .size_full()
                .child(panel_placeholder(
                    LucideIcon::CircleX,
                    "Could not read the summary",
                    message.clone(),
                    cx,
                ))
                .into_any_element(),
        }
    }
}

impl Render for CommandSummaryView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let picker = if self.coordinate_systems.is_empty() {
            None
        } else {
            Some(self.render_picker(cx))
        };
        let body = self.render_body(cx);
        v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .gap(px(SPACE_2))
            .children(picker)
            .child(body)
    }
}
