//! The `ask_user` tool: the agent asks the user a question in the chat and waits.
//!
//! An answer is conversation text only. It never approves an action, changes the
//! permission mode or raises a risk class. Permission requests keep their own card.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use providers::ToolDef;
use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::ToolError;

/// Name of the agent tool. It is listed with the app's action tools, never over MCP.
pub const ASK_USER_TOOL: &str = "ask_user";
/// Fewest options a question may offer.
pub const MIN_QUESTION_OPTIONS: usize = 2;
/// Most options a question may offer.
pub const MAX_QUESTION_OPTIONS: usize = 4;
/// Largest byte length of a question.
pub const MAX_QUESTION_BYTES: usize = 1024;
/// Largest byte length of one option label.
pub const MAX_OPTION_LABEL_BYTES: usize = 80;
/// Largest byte length of one option description.
pub const MAX_OPTION_DESCRIPTION_BYTES: usize = 240;
/// Largest byte length of a typed answer.
pub const MAX_TYPED_ANSWER_BYTES: usize = 2048;
/// Tool error when no user can answer, such as in the evaluation harness.
pub const NO_USER_MESSAGE: &str = "no user is available to answer this question";
/// Tool result when the turn ended before the user answered.
pub const NO_ANSWER_TEXT: &str =
    "The user gave no answer: the turn ended before they answered. Do not assume an answer.";

/// One choice the user can pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskOption {
    pub label: String,
    pub description: String,
}

/// A question the agent asks, already checked against the bounds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskRequest {
    pub question: String,
    pub options: Vec<AskOption>,
    pub multi_select: bool,
}

/// What the user picked: option indices (in display order) and/or typed text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AskAnswer {
    pub chosen: Vec<usize>,
    pub typed: Option<String>,
}

/// The tool definition the model sees.
pub fn ask_user_definition() -> ToolDef {
    ToolDef {
        name: ASK_USER_TOOL.to_string(),
        description: "Ask the user a question in the chat and wait for the answer. Give 2 to 4 \
            options with a short label and description. Set multi_select to true when the user \
            may pick several. The user can always type a different answer. The answer is \
            information only: it does not approve any action."
            .to_string(),
        schema: json!({
            "type": "object",
            "properties": {
                "question": {
                    "type": "string",
                    "description": "The question, in plain words."
                },
                "options": {
                    "type": "array",
                    "minItems": MIN_QUESTION_OPTIONS,
                    "maxItems": MAX_QUESTION_OPTIONS,
                    "items": {
                        "type": "object",
                        "properties": {
                            "label": { "type": "string" },
                            "description": { "type": "string" }
                        },
                        "required": ["label"]
                    }
                },
                "multi_select": {
                    "type": "boolean",
                    "description": "True when the user may pick more than one option."
                }
            },
            "required": ["question", "options"]
        }),
    }
}

/// Checks the arguments of an `ask_user` call. Bad arguments give a tool error.
pub fn parse_ask(arguments: &Value) -> Result<AskRequest, ToolError> {
    let object = arguments
        .as_object()
        .ok_or_else(|| bad("the arguments must be an object"))?;
    let question = object
        .get("question")
        .and_then(Value::as_str)
        .map(str::trim)
        .ok_or_else(|| bad("question must be text"))?;
    if question.is_empty() {
        return Err(bad("question is empty"));
    }
    if question.len() > MAX_QUESTION_BYTES {
        return Err(bad("question is too long"));
    }
    let raw_options = object
        .get("options")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("options must be a list"))?;
    if !(MIN_QUESTION_OPTIONS..=MAX_QUESTION_OPTIONS).contains(&raw_options.len()) {
        return Err(bad("a question needs 2 to 4 options"));
    }
    let mut options: Vec<AskOption> = Vec::with_capacity(raw_options.len());
    for raw in raw_options {
        let option = parse_option(raw)?;
        if options.iter().any(|seen| seen.label == option.label) {
            return Err(bad("two options share a label"));
        }
        options.push(option);
    }
    let multi_select = match object.get("multi_select") {
        None => false,
        Some(value) => value
            .as_bool()
            .ok_or_else(|| bad("multi_select must be true or false"))?,
    };
    Ok(AskRequest {
        question: question.to_owned(),
        options,
        multi_select,
    })
}

fn parse_option(raw: &Value) -> Result<AskOption, ToolError> {
    let object = raw
        .as_object()
        .ok_or_else(|| bad("each option must be an object"))?;
    let label = object
        .get("label")
        .and_then(Value::as_str)
        .map(str::trim)
        .ok_or_else(|| bad("each option needs a text label"))?;
    if label.is_empty() {
        return Err(bad("an option has an empty label"));
    }
    if label.len() > MAX_OPTION_LABEL_BYTES {
        return Err(bad("an option label is too long"));
    }
    let description = match object.get("description") {
        None | Some(Value::Null) => "",
        Some(value) => value
            .as_str()
            .ok_or_else(|| bad("an option description must be text"))?,
    };
    if description.len() > MAX_OPTION_DESCRIPTION_BYTES {
        return Err(bad("an option description is too long"));
    }
    Ok(AskOption {
        label: label.to_owned(),
        description: description.to_owned(),
    })
}

fn bad(reason: &str) -> ToolError {
    ToolError::new(format!("ask_user: {reason}"))
}

/// Checks an answer against its question. Typed text alone is a valid answer.
pub fn check_answer(request: &AskRequest, answer: &AskAnswer) -> Result<(), &'static str> {
    let mut picks = answer.chosen.clone();
    picks.sort_unstable();
    picks.dedup();
    if picks.len() != answer.chosen.len() {
        return Err("the answer picks the same option twice");
    }
    if picks.iter().any(|&ix| ix >= request.options.len()) {
        return Err("the answer picks an option that does not exist");
    }
    if !request.multi_select && picks.len() > 1 {
        return Err("only one option can be picked");
    }
    if answer
        .typed
        .as_ref()
        .is_some_and(|text| text.len() > MAX_TYPED_ANSWER_BYTES)
    {
        return Err("the typed answer is too long");
    }
    let typed = answer.typed.as_deref().unwrap_or("").trim();
    if picks.is_empty() && typed.is_empty() {
        return Err("the answer is empty");
    }
    Ok(())
}

/// The text the model gets for a call. `None` means no answer came in.
pub(crate) fn answer_content(request: &AskRequest, answer: Option<AskAnswer>) -> String {
    let Some(answer) = answer else {
        return NO_ANSWER_TEXT.to_string();
    };
    let labels: Vec<&str> = answer
        .chosen
        .iter()
        .filter_map(|&ix| request.options.get(ix))
        .map(|option| option.label.as_str())
        .collect();
    let mut lines = Vec::new();
    if !labels.is_empty() {
        lines.push(format!("The user chose: {}.", labels.join(", ")));
    }
    if let Some(text) = answer.typed.as_deref().map(str::trim)
        && !text.is_empty()
    {
        lines.push(format!(
            "The user typed: {}",
            truncate(text, MAX_TYPED_ANSWER_BYTES)
        ));
    }
    lines.push("This answer is information only. It does not approve any action.".to_string());
    lines.join("\n")
}

/// The longest prefix of `text` within `max` bytes, cut on a character boundary.
fn truncate(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

struct Waiting {
    reply: oneshot::Sender<AskAnswer>,
    request: AskRequest,
}

/// Holds the questions that wait for an answer, by the id of their tool call.
///
/// The app answers here. An id with no wait, or an answer that breaks the
/// question's bounds, gives `false` and the wait stays open. Dropping a wait,
/// or calling `cancel_all`, ends it with no answer.
#[derive(Clone, Default)]
pub struct QuestionDesk {
    waiting: Arc<Mutex<HashMap<String, Waiting>>>,
}

impl QuestionDesk {
    pub fn new() -> Self {
        Self::default()
    }

    /// Delivers the user's answer to the waiting call. Returns `true` only when
    /// a waiting call received it.
    pub fn answer(&self, call_id: &str, answer: AskAnswer) -> bool {
        let mut waiting = self.lock();
        let valid = match waiting.get(call_id) {
            Some(entry) => check_answer(&entry.request, &answer).is_ok(),
            None => false,
        };
        if !valid {
            return false;
        }
        match waiting.remove(call_id) {
            Some(entry) => entry.reply.send(answer).is_ok(),
            None => false,
        }
    }

    /// Ends one wait with no answer. Returns `true` if it was waiting.
    pub fn cancel(&self, call_id: &str) -> bool {
        self.lock().remove(call_id).is_some()
    }

    /// Ends every wait with no answer, for example when the turn stops.
    pub fn cancel_all(&self) {
        self.lock().clear();
    }

    /// Called by the agent before it shows the question to the app.
    pub(crate) fn wait_for(
        &self,
        call_id: &str,
        request: &AskRequest,
    ) -> oneshot::Receiver<AskAnswer> {
        let (reply, rx) = oneshot::channel();
        let mut waiting = self.lock();
        waiting.retain(|_, entry| !entry.reply.is_closed());
        waiting.insert(
            call_id.to_string(),
            Waiting {
                reply,
                request: request.clone(),
            },
        );
        rx
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Waiting>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(multi: bool) -> AskRequest {
        AskRequest {
            question: "Which orbit?".into(),
            options: vec![
                AskOption {
                    label: "LEO".into(),
                    description: String::new(),
                },
                AskOption {
                    label: "GEO".into(),
                    description: "36000 km".into(),
                },
            ],
            multi_select: multi,
        }
    }

    #[test]
    fn parses_valid_arguments() {
        let args = json!({
            "question": " Which orbit? ",
            "options": [{"label": "LEO"}, {"label": "GEO", "description": "36000 km"}],
            "multi_select": true
        });
        let parsed = parse_ask(&args).unwrap();
        assert_eq!(parsed.question, "Which orbit?");
        assert_eq!(parsed.options.len(), 2);
        assert!(parsed.multi_select);
    }

    #[test]
    fn rejects_bad_arguments() {
        let one_option = json!({"question": "q", "options": [{"label": "A"}]});
        assert!(parse_ask(&one_option).is_err());
        let dup = json!({"question": "q", "options": [{"label": "A"}, {"label": "A"}]});
        assert!(parse_ask(&dup).is_err());
        let empty_label = json!({"question": "q", "options": [{"label": " "}, {"label": "B"}]});
        assert!(parse_ask(&empty_label).is_err());
        let not_object = json!(["q"]);
        assert!(parse_ask(&not_object).is_err());
        let long = json!({"question": "x".repeat(MAX_QUESTION_BYTES + 1),
            "options": [{"label": "A"}, {"label": "B"}]});
        assert!(parse_ask(&long).is_err());
    }

    #[test]
    fn check_answer_applies_the_bounds() {
        let single = request(false);
        let two = AskAnswer {
            chosen: vec![0, 1],
            typed: None,
        };
        assert!(check_answer(&single, &two).is_err());
        let empty = AskAnswer::default();
        assert!(check_answer(&single, &empty).is_err());
        let typed = AskAnswer {
            chosen: Vec::new(),
            typed: Some("neither".into()),
        };
        assert!(check_answer(&single, &typed).is_ok());
        let unknown = AskAnswer {
            chosen: vec![5],
            typed: None,
        };
        assert!(check_answer(&single, &unknown).is_err());
    }

    #[test]
    fn answer_text_says_it_approves_nothing() {
        let answer = AskAnswer {
            chosen: vec![1],
            typed: Some("  also check Mars  ".into()),
        };
        let text = answer_content(&request(false), Some(answer));
        assert!(text.contains("The user chose: GEO."));
        assert!(text.contains("The user typed: also check Mars"));
        assert!(text.contains("does not approve any action"));
        assert_eq!(answer_content(&request(false), None), NO_ANSWER_TEXT);
    }

    #[tokio::test]
    async fn desk_delivers_a_valid_answer_once() {
        let desk = QuestionDesk::new();
        let mut rx = desk.wait_for("call-1", &request(false));
        let bad = AskAnswer {
            chosen: vec![0, 1],
            typed: None,
        };
        assert!(!desk.answer("call-1", bad));
        let good = AskAnswer {
            chosen: vec![0],
            typed: None,
        };
        assert!(desk.answer("call-1", good.clone()));
        assert_eq!(rx.try_recv().unwrap(), good);
        assert!(!desk.answer("call-1", good));
    }

    #[tokio::test]
    async fn cancel_all_ends_the_wait_with_no_answer() {
        let desk = QuestionDesk::new();
        let rx = desk.wait_for("call-2", &request(false));
        desk.cancel_all();
        assert!(rx.await.is_err());
    }
}
