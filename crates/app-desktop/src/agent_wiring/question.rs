//! The user's answer to an agent question, from the card to the waiting call.
//!
//! An answer is conversation text. It goes to the question desk only: it never reaches
//! the approval desk, the permission mode or the risk class.

use agent::AskAnswer;
use gpui_kit::Context;
use ui::components::QuestionAnswer;

use crate::shell::MainWindow;

/// Copies the card's answer into the agent's answer type.
pub(crate) fn to_agent_answer(answer: &QuestionAnswer) -> AskAnswer {
    AskAnswer {
        chosen: answer.chosen.clone(),
        typed: answer.typed.clone(),
    }
}

impl MainWindow {
    /// Delivers the answer to the waiting call. The card is marked answered only when the
    /// call received it. Otherwise the card stays open, and the user can answer again.
    pub(crate) fn agent_question_answer(
        &mut self,
        id: &str,
        answer: &QuestionAnswer,
        cx: &mut Context<Self>,
    ) {
        let delivered = match self.agent_live.as_ref() {
            Some(live) => live.questions.answer(id, to_agent_answer(answer)),
            None => false,
        };
        if delivered {
            self.agent.answer_question(id, answer);
        }
        self.agent_render(cx);
    }
}
