//! Plain data for the agent's question card: options, answers, and text bounds.

use std::collections::BTreeSet;

use crate::components::safe_text::escape_visible_text;

/// Fewest options a question may offer.
pub const MIN_QUESTION_OPTIONS: usize = 2;
/// Most options a question may offer.
pub const MAX_QUESTION_OPTIONS: usize = 4;
/// Largest byte length of a question's text.
pub const MAX_QUESTION_BYTES: usize = 1024;
/// Largest byte length of one option label.
pub const MAX_OPTION_LABEL_BYTES: usize = 80;
/// Largest byte length of one option description.
pub const MAX_OPTION_DESCRIPTION_BYTES: usize = 240;
/// Largest byte length of a typed answer.
pub const MAX_TYPED_ANSWER_BYTES: usize = 2048;

/// Why a question or an answer is not valid.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QuestionError {
    #[error("The question is empty.")]
    EmptyQuestion,
    #[error("The question is longer than {} bytes.", MAX_QUESTION_BYTES)]
    QuestionTooLong,
    #[error("A question needs {} to {} options, not {}.", MIN_QUESTION_OPTIONS, MAX_QUESTION_OPTIONS, .0)]
    OptionCount(usize),
    #[error("Option {} has an empty label.", .0)]
    EmptyLabel(usize),
    #[error("Option {} has a label longer than {} bytes.", .0, MAX_OPTION_LABEL_BYTES)]
    LabelTooLong(usize),
    #[error("Option {} has a description longer than {} bytes.", .0, MAX_OPTION_DESCRIPTION_BYTES)]
    DescriptionTooLong(usize),
    #[error("Two options share the label \"{}\".", .0)]
    DuplicateLabel(String),
    #[error("The answer picks an option that does not exist.")]
    UnknownOption,
    #[error("The answer picks the same option twice.")]
    RepeatedOption,
    #[error("Only one option can be picked for this question.")]
    TooManyChoices,
    #[error("The typed answer is longer than {} bytes.", MAX_TYPED_ANSWER_BYTES)]
    TypedTooLong,
    #[error("The answer has no option and no typed text.")]
    EmptyAnswer,
}

/// One choice on a question card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionOption {
    pub label: String,
    pub description: String,
}

/// What the user chose: option indices (in display order) and/or typed text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuestionAnswer {
    pub chosen: Vec<usize>,
    pub typed: Option<String>,
}

/// Where a question card is in its life.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestionStatus {
    /// Waiting for the user. Options and the answer box are live.
    Open,
    /// The user answered. The answer stays in the conversation.
    Answered(QuestionAnswer),
    /// The turn ended (stop, new conversation, close, quit) with no answer.
    Expired,
}

impl QuestionStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Open => "Waiting for your answer",
            Self::Answered(_) => "Answered",
            Self::Expired => "No answer",
        }
    }
}

/// Plain data describing one question from the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionRequest {
    pub id: String,
    pub question: String,
    pub options: Vec<QuestionOption>,
    pub multi_select: bool,
    pub status: QuestionStatus,
}

/// Sent once when the user answers an open card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestionCardEvent {
    Answered { id: String, answer: QuestionAnswer },
}

impl QuestionRequest {
    /// Builds an open question, or returns why its text or options are not valid.
    pub fn new(
        id: impl Into<String>,
        question: impl Into<String>,
        options: Vec<QuestionOption>,
        multi_select: bool,
    ) -> Result<Self, QuestionError> {
        let request = Self {
            id: id.into(),
            question: question.into(),
            options,
            multi_select,
            status: QuestionStatus::Open,
        };
        request.validate()?;
        Ok(request)
    }

    /// Checks the question text and every option against the length and count bounds.
    pub fn validate(&self) -> Result<(), QuestionError> {
        if self.question.trim().is_empty() {
            return Err(QuestionError::EmptyQuestion);
        }
        if self.question.len() > MAX_QUESTION_BYTES {
            return Err(QuestionError::QuestionTooLong);
        }
        let count = self.options.len();
        if !(MIN_QUESTION_OPTIONS..=MAX_QUESTION_OPTIONS).contains(&count) {
            return Err(QuestionError::OptionCount(count));
        }
        for (ix, option) in self.options.iter().enumerate() {
            validate_option(ix + 1, option)?;
            if self.options[..ix].iter().any(|p| p.label == option.label) {
                return Err(QuestionError::DuplicateLabel(option.label.clone()));
            }
        }
        Ok(())
    }

    /// True while the card still takes answers.
    pub fn is_open(&self) -> bool {
        self.status == QuestionStatus::Open
    }

    /// Checks an answer against this question. It does not check the card's status.
    pub fn check_answer(&self, answer: &QuestionAnswer) -> Result<(), QuestionError> {
        let picks: BTreeSet<usize> = answer.chosen.iter().copied().collect();
        if picks.len() != answer.chosen.len() {
            return Err(QuestionError::RepeatedOption);
        }
        if picks.iter().any(|&ix| ix >= self.options.len()) {
            return Err(QuestionError::UnknownOption);
        }
        if !self.multi_select && picks.len() > 1 {
            return Err(QuestionError::TooManyChoices);
        }
        if answer
            .typed
            .as_ref()
            .is_some_and(|t| t.len() > MAX_TYPED_ANSWER_BYTES)
        {
            return Err(QuestionError::TypedTooLong);
        }
        if picks.is_empty() && !has_text(answer.typed.as_deref()) {
            return Err(QuestionError::EmptyAnswer);
        }
        Ok(())
    }
}

fn validate_option(number: usize, option: &QuestionOption) -> Result<(), QuestionError> {
    if option.label.trim().is_empty() {
        return Err(QuestionError::EmptyLabel(number));
    }
    if option.label.len() > MAX_OPTION_LABEL_BYTES {
        return Err(QuestionError::LabelTooLong(number));
    }
    if option.description.len() > MAX_OPTION_DESCRIPTION_BYTES {
        return Err(QuestionError::DescriptionTooLong(number));
    }
    Ok(())
}

fn has_text(text: Option<&str>) -> bool {
    text.is_some_and(|t| !t.trim().is_empty())
}

/// Builds the answer from the card's picks and the answer box. Typed text is cut at
/// the byte bound on a character boundary. Blank text counts as no typed answer.
pub fn answer_from_input(chosen: Vec<usize>, typed: &str) -> QuestionAnswer {
    let typed = typed.trim();
    let typed =
        (!typed.is_empty()).then(|| truncate_bytes(typed, MAX_TYPED_ANSWER_BYTES).to_owned());
    QuestionAnswer { chosen, typed }
}

/// Returns the longest prefix of `text` within `max` bytes, cut on a character boundary.
pub fn truncate_bytes(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Like `truncate_bytes`, but marks a cut with "..." that counts toward `max`.
pub fn clamp_bytes(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let kept = truncate_bytes(text, max.saturating_sub(3));
    format!("{kept}...")
}

/// Question text and option text made safe to show, with a flag for escaped characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EscapedQuestion {
    pub question: String,
    /// Pairs of (label, description), in display order.
    pub options: Vec<(String, String)>,
    pub had_escaped: bool,
}

/// Escapes control and direction characters, then applies the byte bounds. Model text
/// is bounded here even when the request was built without `QuestionRequest::new`.
pub fn escape_question(request: &QuestionRequest) -> EscapedQuestion {
    let question = escape_visible_text(&request.question);
    let mut had_escaped = question.had_escaped;
    let mut options = Vec::with_capacity(request.options.len());
    for option in &request.options {
        let label = escape_visible_text(&option.label);
        let description = escape_visible_text(&option.description);
        had_escaped |= label.had_escaped || description.had_escaped;
        options.push((
            clamp_bytes(&label.text, MAX_OPTION_LABEL_BYTES),
            clamp_bytes(&description.text, MAX_OPTION_DESCRIPTION_BYTES),
        ));
    }
    EscapedQuestion {
        question: clamp_bytes(&question.text, MAX_QUESTION_BYTES),
        options,
        had_escaped,
    }
}

/// Fixed caption shown on every question card, above the agent's text. The model
/// writes the question and the option labels, so this caption is never taken from it.
pub const QUESTION_CAPTION: &str = "Question from the agent. Answering does not allow any action.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_is_fixed_and_says_answering_allows_nothing() {
        assert_eq!(
            QUESTION_CAPTION,
            "Question from the agent. Answering does not allow any action."
        );
    }
}
