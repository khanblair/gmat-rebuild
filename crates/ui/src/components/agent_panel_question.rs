//! Builds the question cards of the agent conversation.
//!
//! A card needs a window to build its answer box. The panel rebuilds its rows whenever
//! the conversation changes, so cards are built on the next render, which has a window.

use gpui_kit::{AppContext as _, Context, Entity, Subscription, Window};

use crate::components::{
    AgentPanel, agent_model::AgentPanelEvent, agent_panel_rows::AgentConversationRow,
    question_card::QuestionCard, question_model::QuestionCardEvent,
};

/// The cards of the question rows, oldest first.
pub(crate) fn question_cards_in(rows: &[AgentConversationRow]) -> Vec<Entity<QuestionCard>> {
    rows.iter()
        .filter_map(|row| match row {
            AgentConversationRow::Question { card, .. } => card.clone(),
            _ => None,
        })
        .collect()
}

/// Builds a card for every question row that has none yet. Each card's answer is
/// re-emitted by the panel as `AgentPanelEvent::QuestionAnswered`.
pub(crate) fn fill_question_cards(
    rows: &mut [AgentConversationRow],
    subs: &mut Vec<Subscription>,
    window: &mut Window,
    cx: &mut Context<AgentPanel>,
) {
    for row in rows.iter_mut() {
        let AgentConversationRow::Question { request, card } = row else {
            continue;
        };
        if card.is_some() {
            continue;
        }
        let request = request.clone();
        let entity = cx.new(|cx| QuestionCard::new(request, window, cx));
        subs.push(
            cx.subscribe(&entity, |_, _, event: &QuestionCardEvent, cx| {
                let QuestionCardEvent::Answered { id, answer } = event;
                cx.emit(AgentPanelEvent::QuestionAnswered {
                    id: id.clone(),
                    answer: answer.clone(),
                });
            }),
        );
        *card = Some(entity);
    }
}
