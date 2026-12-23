//! Pure tests for the question card model: bounds, answer checks and safe display text.

use ui::components::{
    MAX_OPTION_DESCRIPTION_BYTES, MAX_OPTION_LABEL_BYTES, MAX_QUESTION_BYTES,
    MAX_TYPED_ANSWER_BYTES, QuestionAnswer, QuestionError, QuestionOption, QuestionRequest,
    QuestionStatus, answer_from_input, clamp_bytes, escape_question, truncate_bytes,
};

fn option(label: &str) -> QuestionOption {
    QuestionOption {
        label: label.to_owned(),
        description: String::new(),
    }
}

fn two_options(multi: bool) -> QuestionRequest {
    QuestionRequest::new("q", "Pick", vec![option("A"), option("B")], multi).expect("valid")
}

#[test]
fn truncate_keeps_character_boundaries() {
    assert_eq!(truncate_bytes("abcdef", 4), "abcd");
    // "é" is two bytes; cutting at byte 1 must back off to 0.
    assert_eq!(truncate_bytes("é", 1), "");
    assert_eq!(clamp_bytes("abcdef", 5), "ab...");
    assert_eq!(clamp_bytes("abc", 5), "abc");
}

#[test]
fn answer_from_input_trims_and_bounds_typed_text() {
    assert_eq!(answer_from_input(vec![], "   ").typed, None);
    let long = "x".repeat(MAX_TYPED_ANSWER_BYTES + 10);
    let typed = answer_from_input(vec![], &long).typed.expect("typed");
    assert_eq!(typed.len(), MAX_TYPED_ANSWER_BYTES);
    let padded = answer_from_input(vec![1], "  Hohmann  ");
    assert_eq!(padded.typed.as_deref(), Some("Hohmann"));
    assert_eq!(padded.chosen, vec![1]);
}

#[test]
fn new_rejects_option_counts_outside_bounds() {
    let one = QuestionRequest::new("q", "Pick", vec![option("A")], false);
    assert_eq!(one, Err(QuestionError::OptionCount(1)));
    let five = (0..5).map(|i| option(&format!("O{i}"))).collect();
    assert_eq!(
        QuestionRequest::new("q", "Pick", five, false),
        Err(QuestionError::OptionCount(5))
    );
}

#[test]
fn new_rejects_empty_and_duplicate_text() {
    assert_eq!(
        QuestionRequest::new("q", "  ", vec![option("A"), option("B")], false),
        Err(QuestionError::EmptyQuestion)
    );
    let dup = vec![option("A"), option("A")];
    assert_eq!(
        QuestionRequest::new("q", "Pick", dup, false),
        Err(QuestionError::DuplicateLabel("A".to_owned()))
    );
    let blank = vec![option(" "), option("B")];
    assert_eq!(
        QuestionRequest::new("q", "Pick", blank, false),
        Err(QuestionError::EmptyLabel(1))
    );
}

#[test]
fn new_rejects_lengths_over_the_bounds() {
    let long_question = "q".repeat(MAX_QUESTION_BYTES + 1);
    assert_eq!(
        QuestionRequest::new("q", long_question, vec![option("A"), option("B")], false),
        Err(QuestionError::QuestionTooLong)
    );
    let long_label = vec![option(&"L".repeat(MAX_OPTION_LABEL_BYTES + 1)), option("B")];
    assert_eq!(
        QuestionRequest::new("q", "Pick", long_label, false),
        Err(QuestionError::LabelTooLong(1))
    );
    let long_desc = QuestionOption {
        label: "A".to_owned(),
        description: "d".repeat(MAX_OPTION_DESCRIPTION_BYTES + 1),
    };
    assert_eq!(
        QuestionRequest::new("q", "Pick", vec![long_desc, option("B")], false),
        Err(QuestionError::DescriptionTooLong(1))
    );
}

#[test]
fn single_select_refuses_two_picks() {
    let two = QuestionAnswer {
        chosen: vec![0, 1],
        typed: None,
    };
    assert_eq!(
        two_options(false).check_answer(&two),
        Err(QuestionError::TooManyChoices)
    );
    assert_eq!(two_options(true).check_answer(&two), Ok(()));
}

#[test]
fn check_answer_rejects_unknown_repeated_and_empty_answers() {
    let q = two_options(true);
    let unknown = QuestionAnswer {
        chosen: vec![2],
        typed: None,
    };
    assert_eq!(q.check_answer(&unknown), Err(QuestionError::UnknownOption));
    let repeated = QuestionAnswer {
        chosen: vec![1, 1],
        typed: None,
    };
    assert_eq!(
        q.check_answer(&repeated),
        Err(QuestionError::RepeatedOption)
    );
    assert_eq!(
        q.check_answer(&QuestionAnswer::default()),
        Err(QuestionError::EmptyAnswer)
    );
    let typed_only = QuestionAnswer {
        chosen: vec![],
        typed: Some("Something else".to_owned()),
    };
    assert_eq!(q.check_answer(&typed_only), Ok(()));
}

#[test]
fn check_answer_rejects_typed_text_over_the_bound() {
    let q = two_options(false);
    let too_long = QuestionAnswer {
        chosen: vec![],
        typed: Some("x".repeat(MAX_TYPED_ANSWER_BYTES + 1)),
    };
    assert_eq!(q.check_answer(&too_long), Err(QuestionError::TypedTooLong));
}

#[test]
fn only_open_status_is_open() {
    let mut q = two_options(false);
    assert!(q.is_open());
    q.status = QuestionStatus::Expired;
    assert!(!q.is_open());
}

#[test]
fn escape_question_escapes_and_bounds_model_text() {
    let request = QuestionRequest {
        id: "q".to_owned(),
        question: "Use\u{202E} this?".to_owned(),
        options: vec![QuestionOption {
            label: "A\tB".to_owned(),
            description: "d".repeat(MAX_OPTION_DESCRIPTION_BYTES * 2),
        }],
        multi_select: false,
        status: QuestionStatus::Open,
    };
    let escaped = escape_question(&request);
    assert!(escaped.had_escaped);
    assert_eq!(escaped.question, "Use\\u{202E} this?");
    assert_eq!(escaped.options[0].0, "A\\tB");
    assert!(escaped.options[0].1.len() <= MAX_OPTION_DESCRIPTION_BYTES);
    assert!(escaped.options[0].1.ends_with("..."));
}
