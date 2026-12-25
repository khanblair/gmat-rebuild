//! The empty conversation of `AgentPanel`: what the agent does and questions to start with, or
//! "Connect a provider" when no provider has a key.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Theme,
        button::{Button, ButtonVariants as _},
        v_flex,
    },
    div, px,
};

use crate::{
    components::{
        agent_panel_rows::CloseCallback,
        panel_placeholder::{PlaceholderAction, panel_placeholder_with_actions},
        safe_text::escape_layout_text,
    },
    tokens::{
        CONTROL_HEIGHT, RADIUS_CARD, SPACE_3, SPACE_4, SPACE_5, TYPE_BODY_SIZE, TYPE_DENSE_SIZE,
    },
};

const ABOUT_AGENT: &str = "The agent reads this workspace, edits scripts and runs missions. It \
                           reports only numbers it read from a run.";

/// Height of a one line suggestion.
const SUGGESTION_HEIGHT: f32 = CONTROL_HEIGHT + SPACE_3;

/// Sends the text of the suggestion the user pressed.
pub(crate) type PickCallback = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// The empty state's title with no mission open: "Ask about this mission" with a provider key,
/// else "Connect a provider".
pub(crate) fn empty_state_title(connected: bool) -> &'static str {
    if connected {
        "Ask about this mission"
    } else {
        "Connect a provider"
    }
}

/// What the app knows about the open mission.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MissionContext {
    /// The mission's file name.
    pub name: Option<String>,
    /// Questions that are true for this mission. Pressing one sends it.
    pub suggestions: Vec<String>,
}

impl MissionContext {
    /// "Ask about Hohmann.script", or the fallback with no mission.
    pub(crate) fn title(&self) -> String {
        match &self.name {
            Some(name) => format!("Ask about {}", escape_layout_text(name).text),
            None => empty_state_title(true).to_owned(),
        }
    }
}

/// With no provider key: asks the user to connect one, and offers the Provider settings button.
pub(crate) fn render_connect_state(open_settings: Option<CloseCallback>, cx: &App) -> AnyElement {
    let actions = open_settings
        .map(|handler| {
            vec![PlaceholderAction::new(
                "agent-connect-provider",
                "Provider settings",
                move |window, cx| handler(window, cx),
            )]
        })
        .unwrap_or_default();
    div()
        .id("agent-panel-empty")
        .test_support()
        .size_full()
        .child(panel_placeholder_with_actions(
            LucideIcon::Bot,
            empty_state_title(false),
            "Add an API key for one provider. The agent needs a key to answer.",
            actions,
            cx,
        ))
        .into_any_element()
}

/// With a key: the title, what the agent does, and the suggestions, at the foot of the space.
pub(crate) fn render_suggestions(
    mission: &MissionContext,
    on_pick: PickCallback,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let suggestions = mission
        .suggestions
        .iter()
        .enumerate()
        .map(|(ix, text)| suggestion(ix, text.clone(), on_pick.clone(), theme));
    v_flex()
        .id("agent-panel-empty")
        .test_support()
        .size_full()
        .min_w_0()
        .justify_end()
        .overflow_y_scroll()
        .px(px(SPACE_5))
        .pb(px(SPACE_3))
        .gap(px(SPACE_3))
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(TYPE_BODY_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .child(mission.title()),
        )
        .child(
            div()
                .flex_shrink_0()
                .whitespace_normal()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.muted_foreground)
                .child(ABOUT_AGENT),
        )
        .children(suggestions)
        .into_any_element()
}

fn suggestion(
    ix: usize,
    text: String,
    on_pick: PickCallback,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let shown = escape_layout_text(&text).text;
    Button::new(ElementId::Name(format!("agent-suggestion-{ix}").into()))
        .ghost()
        .w_full()
        .h_auto()
        .min_h(px(SUGGESTION_HEIGHT))
        .flex_shrink_0()
        .px(px(SPACE_4))
        .py(px(SPACE_3))
        .rounded(px(RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .tab_stop(true)
        .accessibility_label(shown.clone())
        .on_click(move |_, window, cx| on_pick(text.clone(), window, cx))
        .child(
            div()
                .w_full()
                .min_w_0()
                .whitespace_normal()
                .text_left()
                .text_size(px(TYPE_BODY_SIZE))
                .child(shown),
        )
}

#[cfg(test)]
mod tests {
    use super::{MissionContext, empty_state_title};

    #[test]
    fn empty_state_asks_for_a_key_until_one_is_set() {
        assert_eq!(empty_state_title(false), "Connect a provider");
        assert_eq!(empty_state_title(true), "Ask about this mission");
    }

    #[test]
    fn the_title_names_the_open_mission() {
        let none = MissionContext::default();
        assert_eq!(none.title(), "Ask about this mission");
        let open = MissionContext {
            name: Some("Hohmann.script".to_owned()),
            suggestions: Vec::new(),
        };
        assert_eq!(open.title(), "Ask about Hohmann.script");
    }
}
