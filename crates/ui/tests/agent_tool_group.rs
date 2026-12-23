//! Tool call rows in the agent conversation: each row is one line high, rows that follow each
//! other touch in one list, and the approval card keeps its buttons inside the card at 320 px.

mod common;

use common::*;
use gpui_kit::{TestAppContext, VisualTestContext, px, size, test::TestWindowExt as _};
use ui::{
    components::{
        AgentConversationState, AgentPanel, AgentTurnState, ApprovalRequest, ApprovalState,
        ConversationItem, DiffContent, RiskClass, ToolCallItem, ToolCallState,
    },
    tokens::TYPE_DENSE_LINE,
};

const PANEL_WIDTH: f32 = 320.0;

fn tool(id: &str) -> ConversationItem {
    ConversationItem::ToolCall(ToolCallItem {
        id: id.to_owned(),
        action: "Read file".to_owned(),
        target: format!("missions/{id}.script"),
        state: ToolCallState::Done,
        arguments: Vec::new(),
        detail: None,
        diff: DiffContent::None,
        expanded: false,
        undo: None,
    })
}

fn edit_approval(id: &str) -> ConversationItem {
    ConversationItem::Approval(ApprovalRequest {
        id: id.to_owned(),
        action: "Write the mission file".to_owned(),
        changes_files: true,
        files: vec!["missions/a.script".to_owned()],
        arguments: Vec::new(),
        diff: DiffContent::None,
        risk: RiskClass::Edit,
        state: ApprovalState::Pending,
        incomplete_reason: None,
    })
}

/// Opens an agent panel `PANEL_WIDTH` wide and shows `items` in it.
fn show(cx: &mut TestAppContext, items: Vec<ConversationItem>) -> &mut VisualTestContext {
    let (panel, visual) = open_in_root(cx, AgentPanel::new);
    visual.simulate_resize(size(px(PANEL_WIDTH), px(640.0)));
    settle(visual);
    let state = AgentConversationState {
        mode: Default::default(),
        turn_state: AgentTurnState::Idle,
        items,
    };
    visual.update(|_, app| panel.update(app, |panel, cx| panel.set_conversation_state(state, cx)));
    settle(visual);
    visual
}

#[gpui_kit::test]
fn tool_call_rows_are_one_line_high(cx: &mut TestAppContext) {
    let visual = show(cx, vec![tool("r1"), tool("r2"), tool("r3")]);
    visual.update(|window, _| {
        for id in ["tool-row-r1", "tool-row-r2", "tool-row-r3"] {
            let height = window.find(id).bounds().size.height;
            assert!(
                height < px(TYPE_DENSE_LINE * 2.0),
                "{id} is {height:?} tall: its header is more than one line"
            );
        }
    });
}

#[gpui_kit::test]
fn tool_call_rows_that_follow_each_other_touch(cx: &mut TestAppContext) {
    let visual = show(cx, vec![tool("r1"), tool("r2"), tool("r3")]);
    visual.update(|window, _| {
        let pairs = [
            ("tool-row-r1", "tool-row-r2"),
            ("tool-row-r2", "tool-row-r3"),
        ];
        for (above, below) in pairs {
            let upper = window.find(above).bounds();
            let lower = window.find(below).bounds();
            // Only the one-pixel divider sits between grouped rows; no gap of padding does.
            assert!(
                lower.top() <= upper.bottom() + px(2.0),
                "{below} starts {:?} below {above}, which ends at {:?}: the rows do not touch",
                lower.top(),
                upper.bottom()
            );
        }
    });
}

#[gpui_kit::test]
fn approval_buttons_stay_inside_the_card_at_320_px(cx: &mut TestAppContext) {
    let visual = show(cx, vec![edit_approval("ap-1")]);
    visual.update(|window, _| {
        let card = window.find("approval-card-ap-1").bounds();
        for id in ["approval-refuse-ap-1", "approval-allow-ap-1"] {
            let button = window.find(id).bounds();
            assert!(
                button.left() >= card.left() && button.right() <= card.right(),
                "{id} spans {:?}..{:?} but the card spans {:?}..{:?}",
                button.left(),
                button.right(),
                card.left(),
                card.right()
            );
            assert!(
                button.bottom() <= card.bottom(),
                "{id} is drawn below the card at {PANEL_WIDTH} px"
            );
        }
    });
}
