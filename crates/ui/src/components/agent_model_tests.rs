//! Unit tests for the approval rules and the undo offer in `agent_model`.

use crate::components::{
    agent_model::{
        ApprovalRequest, ApprovalState, DiffContent, RiskClass, ToolCallState, UndoOffer,
        UndoStatus,
    },
    safe_text::{MAX_DIFF_LINE_BYTES, MAX_FIELD_BYTES},
};

fn base_request(risk: RiskClass) -> ApprovalRequest {
    ApprovalRequest {
        id: "req-1".to_owned(),
        action: "Edit Hohmann.script".to_owned(),
        changes_files: true,
        files: vec!["Hohmann.script".to_owned()],
        arguments: vec![("path".to_owned(), "Hohmann.script".to_owned())],
        diff: DiffContent::Text {
            before: "a\n".to_owned(),
            after: "b\n".to_owned(),
        },
        risk,
        state: ApprovalState::Pending,
        incomplete_reason: None,
    }
}

fn offer(status: UndoStatus) -> UndoOffer {
    UndoOffer {
        path: "Hohmann.script".to_owned(),
        after_digest: "digest-after".to_owned(),
        status,
    }
}

#[test]
fn only_edit_risk_shows_session_button() {
    assert!(!base_request(RiskClass::Read).shows_session_button());
    assert!(base_request(RiskClass::Edit).shows_session_button());
    assert!(!base_request(RiskClass::External).shows_session_button());
    assert!(!base_request(RiskClass::Forbidden).shows_session_button());
}

#[test]
fn forbidden_request_cannot_be_allowed() {
    let req = base_request(RiskClass::Forbidden);
    assert!(!req.allow_enabled());
    assert!(!req.session_allow_enabled());
}

#[test]
fn unshowable_content_disables_both_allow_buttons() {
    let mut unavailable = base_request(RiskClass::Edit);
    unavailable.diff = DiffContent::Unavailable {
        reason: "Binary file cannot be shown as a diff.".to_owned(),
    };
    assert!(!unavailable.allow_enabled());
    assert!(!unavailable.session_allow_enabled());
    assert!(unavailable.unshowable_reason().is_some());

    let mut incomplete = base_request(RiskClass::Edit);
    incomplete.incomplete_reason = Some("Diff was truncated by the host.".to_owned());
    assert!(!incomplete.allow_enabled());
    assert!(!incomplete.session_allow_enabled());

    let mut huge_line = base_request(RiskClass::Edit);
    huge_line.diff = DiffContent::Text {
        before: "x".repeat(MAX_DIFF_LINE_BYTES + 1),
        after: "y".to_owned(),
    };
    assert!(!huge_line.allow_enabled());
    assert!(!huge_line.session_allow_enabled());

    let mut huge_path = base_request(RiskClass::Edit);
    huge_path.files = vec!["a".repeat(MAX_FIELD_BYTES + 1)];
    assert!(!huge_path.allow_enabled());
    assert!(!huge_path.session_allow_enabled());
}

#[test]
fn diff_and_file_requirement_follows_changes_files_not_risk_class() {
    let mut edit_run = base_request(RiskClass::Edit);
    edit_run.action = "Run Hohmann.script".to_owned();
    edit_run.changes_files = false;
    edit_run.files.clear();
    edit_run.diff = DiffContent::None;
    assert!(edit_run.allow_enabled());
    assert!(edit_run.shows_session_button());
    assert!(edit_run.session_allow_enabled());
    assert!(edit_run.unshowable_reason().is_none());

    let mut edit_file_no_diff = base_request(RiskClass::Edit);
    edit_file_no_diff.changes_files = true;
    edit_file_no_diff.diff = DiffContent::None;
    assert!(!edit_file_no_diff.allow_enabled());
    assert!(!edit_file_no_diff.session_allow_enabled());

    let mut ext_file_no_diff = base_request(RiskClass::External);
    ext_file_no_diff.changes_files = true;
    ext_file_no_diff.diff = DiffContent::None;
    assert!(!ext_file_no_diff.allow_enabled());
    assert!(!ext_file_no_diff.shows_session_button());
    assert!(ext_file_no_diff.unshowable_reason().is_some());

    let mut ext_file_no_files = base_request(RiskClass::External);
    ext_file_no_files.changes_files = true;
    ext_file_no_files.files.clear();
    assert!(!ext_file_no_files.allow_enabled());

    let mut ext_no_change = base_request(RiskClass::External);
    ext_no_change.changes_files = false;
    ext_no_change.diff = DiffContent::None;
    ext_no_change.files.clear();
    assert!(ext_no_change.allow_enabled());
    assert!(!ext_no_change.shows_session_button());

    let mut unavailable_non_file = base_request(RiskClass::Edit);
    unavailable_non_file.changes_files = false;
    unavailable_non_file.files.clear();
    unavailable_non_file.diff = DiffContent::Unavailable {
        reason: "Output could not be shown.".to_owned(),
    };
    assert!(!unavailable_non_file.allow_enabled());
    assert!(!unavailable_non_file.session_allow_enabled());
}

#[test]
fn empty_required_fields_count_as_unshowable() {
    let mut empty_action = base_request(RiskClass::External);
    empty_action.action = "   ".to_owned();
    assert!(!empty_action.allow_enabled());
    assert!(empty_action.unshowable_reason().is_some());

    let mut edit_no_files = base_request(RiskClass::Edit);
    edit_no_files.files.clear();
    assert!(!edit_no_files.allow_enabled());
    assert!(!edit_no_files.session_allow_enabled());

    let mut empty_path = base_request(RiskClass::External);
    empty_path.files = vec!["valid.script".to_owned(), "  ".to_owned()];
    assert!(!empty_path.allow_enabled());

    let mut empty_arg_name = base_request(RiskClass::Edit);
    empty_arg_name.arguments = vec![("".to_owned(), "value".to_owned())];
    assert!(!empty_arg_name.allow_enabled());
    assert!(!empty_arg_name.session_allow_enabled());
}

#[test]
fn settled_requests_disable_allow_buttons() {
    let mut allowed = base_request(RiskClass::Edit);
    allowed.state = ApprovalState::Allowed;
    assert!(!allowed.allow_enabled());
    assert!(!allowed.session_allow_enabled());

    let mut refused = base_request(RiskClass::Edit);
    refused.state = ApprovalState::Refused;
    assert!(!refused.allow_enabled());
    assert!(!refused.session_allow_enabled());
}

#[test]
fn undo_button_shows_only_on_a_finished_row_with_an_open_offer() {
    let open = offer(UndoStatus::Offered);
    assert!(open.shows_button(ToolCallState::Done));
    assert!(!open.shows_button(ToolCallState::Running));
    assert!(!open.shows_button(ToolCallState::Failed));
    assert!(open.button_enabled());

    let running = offer(UndoStatus::Running);
    assert!(running.shows_button(ToolCallState::Done));
    assert!(!running.button_enabled());

    let restored = offer(UndoStatus::Restored);
    assert!(!restored.shows_button(ToolCallState::Done));
    assert!(restored.message().is_some());
}

#[test]
fn undo_messages_say_what_happened() {
    let restored = offer(UndoStatus::Restored);
    let text = restored.message().unwrap_or_default();
    assert!(text.contains("Hohmann.script"), "{text}");
    assert!(text.starts_with("Restored"), "{text}");

    let refused = offer(UndoStatus::Refused {
        reason: "the file changed after this edit".to_owned(),
    });
    let text = refused.message().unwrap_or_default();
    assert_eq!(text, "Undo refused: the file changed after this edit");
    assert!(!refused.button_enabled());
    assert!(!refused.shows_button(ToolCallState::Done));
}
