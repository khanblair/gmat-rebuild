//! Chat box in the style of Claude and Codex. One rounded box holds the text field. Its bottom
//! row has the mode, model and effort controls, then a round button: Send when idle, Stop while
//! the agent runs.

use gpui_kit::{
    AnyElement, App, Entity, FocusHandle, IntoElement, ParentElement, Styled,
    assets::IconName as LucideIcon,
    component::{
        Disableable as _, Sizable as _, Theme,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Textarea, TextareaState},
        v_flex,
    },
    div, px,
};

use crate::{
    components::agent_panel_rows::CloseCallback,
    tokens::{CONTROL_HEIGHT, RADIUS_COMPOSER, SPACE_2, SPACE_3, TYPE_DENSE_SIZE},
};

/// Element id of the text field. The agent panel uses the same id today.
pub const COMPOSER_INPUT_ID: &str = "agent-input";

/// Element id of the Send button. The agent panel uses the same id today.
pub const SEND_BUTTON_ID: &str = "agent-send";

/// Element id of the Stop button. The agent panel uses the same id today.
pub const STOP_BUTTON_ID: &str = "agent-stop";

/// What Return does in the text field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EnterAction {
    Send,
    NewLine,
}

/// Return sends. Shift+Return adds a line.
pub(crate) fn enter_action(shift: bool) -> EnterAction {
    if shift {
        EnterAction::NewLine
    } else {
        EnterAction::Send
    }
}

/// Whether the text can go to the agent now. Blank text never sends, and nothing sends while a
/// turn runs.
pub(crate) fn can_send(text: &str, is_running: bool) -> bool {
    !is_running && !text.trim().is_empty()
}

/// The round action button: Send when idle, Stop while the agent runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActionButton {
    Send,
    Stop,
}

impl ActionButton {
    pub(crate) fn for_turn(is_running: bool) -> Self {
        if is_running { Self::Stop } else { Self::Send }
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Send => SEND_BUTTON_ID,
            Self::Stop => STOP_BUTTON_ID,
        }
    }

    pub(crate) fn accessibility_label(self) -> &'static str {
        match self {
            Self::Send => "Send message to agent",
            Self::Stop => "Stop turn",
        }
    }
}

/// Inputs for [`render_composer`]. The mode, model and effort controls come in as elements.
pub(crate) struct ComposerProps<'a> {
    pub input: &'a Entity<TextareaState>,
    pub mode: AnyElement,
    pub model: AnyElement,
    pub effort: AnyElement,
    pub is_running: bool,
    pub send_focus: &'a FocusHandle,
    pub stop_focus: &'a FocusHandle,
    pub on_send: CloseCallback,
    pub on_stop: CloseCallback,
}

/// Draws the chat box. The text field has no border of its own. Its height grows from 1 to 8
/// lines, set where the state is created.
pub(crate) fn render_composer(
    props: ComposerProps<'_>,
    theme: &Theme,
    cx: &App,
) -> impl IntoElement + use<> {
    let text = props.input.read(cx).value().to_string();
    let sendable = can_send(&text, props.is_running);
    let textarea = Textarea::new(props.input)
        .accessibility_id(COMPOSER_INPUT_ID)
        .aria_label("Message to agent")
        .appearance(false)
        .w_full()
        .min_w_0()
        .text_size(px(TYPE_DENSE_SIZE));
    let action = render_action_button(&props, sendable);

    v_flex()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .gap(px(SPACE_2))
        .p(px(SPACE_3))
        .rounded(px(RADIUS_COMPOSER))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(textarea)
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .items_center()
                .gap(px(SPACE_2))
                .child(props.mode)
                .child(props.model)
                .child(props.effort)
                .child(div().flex_1())
                .child(action),
        )
}

/// Builds the round Send or Stop button. Send is disabled, and not a Tab stop, when the text
/// cannot be sent.
fn render_action_button(props: &ComposerProps<'_>, sendable: bool) -> AnyElement {
    let kind = ActionButton::for_turn(props.is_running);
    let icon = match kind {
        ActionButton::Send => LucideIcon::ArrowUp,
        ActionButton::Stop => LucideIcon::Square,
    };
    let base = Button::new(kind.id())
        .small()
        .icon(icon)
        .accessibility_label(kind.accessibility_label())
        .w(px(CONTROL_HEIGHT))
        .h(px(CONTROL_HEIGHT))
        .rounded(px(RADIUS_COMPOSER));

    match kind {
        ActionButton::Stop => {
            let on_stop = props.on_stop.clone();
            base.outline()
                .track_focus(props.stop_focus)
                .tab_stop(true)
                .on_click(move |_, window, cx| on_stop(window, cx))
                .into_any_element()
        }
        ActionButton::Send => {
            let on_send = props.on_send.clone();
            let button = base
                .primary()
                .disabled(!sendable)
                .on_click(move |_, window, cx| on_send(window, cx));
            if sendable {
                button
                    .track_focus(props.send_focus)
                    .tab_stop(true)
                    .into_any_element()
            } else {
                button.into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn return_sends_and_shift_return_adds_a_line() {
        assert_eq!(enter_action(false), EnterAction::Send);
        assert_eq!(enter_action(true), EnterAction::NewLine);
    }

    #[test]
    fn blank_text_does_not_send() {
        assert!(!can_send("", false));
        assert!(!can_send("  \n\t ", false));
        assert!(can_send(" hi ", false));
    }

    #[test]
    fn nothing_sends_while_running() {
        assert!(!can_send("hi", true));
    }

    #[test]
    fn stop_replaces_send_while_running() {
        assert_eq!(ActionButton::for_turn(true), ActionButton::Stop);
        assert_eq!(ActionButton::Stop.id(), "agent-stop");
        assert_eq!(ActionButton::Stop.accessibility_label(), "Stop turn");
        assert_eq!(ActionButton::for_turn(false), ActionButton::Send);
        assert_eq!(ActionButton::Send.id(), "agent-send");
        assert_eq!(
            ActionButton::Send.accessibility_label(),
            "Send message to agent"
        );
    }

    #[test]
    fn input_keeps_the_panel_id() {
        assert_eq!(COMPOSER_INPUT_ID, "agent-input");
    }
}
