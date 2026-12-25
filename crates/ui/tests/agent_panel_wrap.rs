//! Layout window tests for the agent conversation: a 200 character token and a long
//! sentence wrap inside the window at 320 px and at 560 px, and no row is drawn past the
//! right edge.

mod common;

use common::*;
use gpui_kit::{TestAppContext, px, size, test::TestWindowExt as _};
use ui::{
    components::{AgentConversationState, AgentPanel, AgentTurnState, ConversationItem, TurnEnd},
    tokens::TYPE_DENSE_LINE,
};

/// The id of the end-of-turn row: the fourth item of `items`.
const END_LINE_ID: &str = "agent-end-line-3";

fn items() -> Vec<ConversationItem> {
    let token = "A".repeat(200);
    vec![
        ConversationItem::UserMessage {
            id: "u1".to_owned(),
            text: token.clone(),
        },
        ConversationItem::AgentText {
            id: "a-short".to_owned(),
            text: "Hi".to_owned(),
        },
        ConversationItem::AgentText {
            id: "a-long".to_owned(),
            text: format!(
                "{token} The burn lasts long enough that it has to wrap across several lines at this width."
            ),
        },
        ConversationItem::EndLine {
            kind: TurnEnd::Error,
            detail: Some(format!("The engine stopped on a long cause. {token}")),
        },
    ]
}

/// The window is tall enough for every row at once: the list draws only the rows in view.
fn assert_rows_inside(cx: &mut TestAppContext, width: f32) {
    let (panel, visual) = open_in_root(cx, AgentPanel::new);
    visual.simulate_resize(size(px(width), px(1000.0)));
    settle(visual);

    let state = AgentConversationState {
        mode: Default::default(),
        turn_state: AgentTurnState::Streaming,
        items: items(),
    };
    visual.update(|_, app| panel.update(app, |panel, cx| panel.set_conversation_state(state, cx)));
    settle(visual);

    visual.update(|window, _| {
        let limit = px(width);
        // The end-of-turn line and the working line sit inside the window too.
        for id in [
            "agent-msg-u1",
            "agent-msg-a-short",
            "agent-msg-a-long",
            END_LINE_ID,
            "agent-working",
        ] {
            let bounds = window.find(id).bounds();
            assert!(
                bounds.right() <= limit,
                "{id} ends at {:?} in a {width} px window",
                bounds.right()
            );
            assert!(bounds.left() >= px(0.0), "{id} starts left of the window");
        }
        // The end line wraps its long cause under the word: it is taller than one line.
        let end_height = window.find(END_LINE_ID).bounds().size.height;
        assert!(
            end_height >= px(TYPE_DENSE_LINE * 2.0),
            "end line {end_height:?} is one line tall; its long cause does not wrap"
        );
        // The working line is one line of text: its height stays under two lines.
        let working_height = window.find("agent-working").bounds().size.height;
        assert!(
            working_height < px(TYPE_DENSE_LINE * 2.0),
            "working line is {working_height:?} tall; it is more than one line"
        );
        // Your message is a bubble at most 85% of the panel wide, on the right side.
        let bubble = window.find("agent-msg-u1").bounds();
        assert!(
            bubble.size.width <= px(width * 0.85),
            "user bubble is {:?} wide in a {width} px panel",
            bubble.size.width
        );
        assert!(
            bubble.right() >= px(width * 0.9),
            "user bubble does not sit at the right edge: right at {:?}",
            bubble.right()
        );
        // Accessibility labels keep "You" and "Agent" although no label is drawn.
        let you_label = window.find("agent-msg-u1").label().map(str::to_owned);
        assert_eq!(you_label, Some(format!("You: {}", "A".repeat(200))));
        let agent_label = window.find("agent-msg-a-short").label().map(str::to_owned);
        assert_eq!(agent_label, Some("Agent: Hi".to_owned()));
        // The long agent row must wrap: it is at least two text lines taller than the
        // one-line row, so the test cannot pass with nothing drawn.
        let short = window.find("agent-msg-a-short").bounds().size.height;
        let long = window.find("agent-msg-a-long").bounds().size.height;
        assert!(
            long - short >= px(TYPE_DENSE_LINE * 2.0),
            "long agent row {long:?} is not taller than the short row {short:?} by two lines"
        );
    });
}

#[gpui_kit::test]
fn agent_rows_stay_inside_a_320_px_window(cx: &mut TestAppContext) {
    assert_rows_inside(cx, 320.0);
}

#[gpui_kit::test]
fn agent_rows_stay_inside_a_560_px_window(cx: &mut TestAppContext) {
    assert_rows_inside(cx, 560.0);
}
