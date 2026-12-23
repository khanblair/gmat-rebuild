//! Layout window tests for the agent conversation: a 200 character token and a long
//! sentence wrap inside the window at 320 px and at 560 px, and no row is drawn past the
//! right edge.

mod common;

use common::*;
use gpui_kit::{TestAppContext, px, size, test::TestWindowExt as _};
use ui::{
    components::{AgentConversationState, AgentPanel, AgentTurnState, ConversationItem},
    tokens::TYPE_DENSE_LINE,
};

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
    ]
}

fn assert_rows_inside(cx: &mut TestAppContext, width: f32) {
    let (panel, visual) = open_in_root(cx, AgentPanel::new);
    visual.simulate_resize(size(px(width), px(640.0)));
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
        for id in ["agent-msg-u1", "agent-msg-a-short", "agent-msg-a-long"] {
            let bounds = window.find(id).bounds();
            assert!(
                bounds.right() <= limit,
                "{id} ends at {:?} in a {width} px window",
                bounds.right()
            );
            assert!(bounds.left() >= px(0.0), "{id} starts left of the window");
        }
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
