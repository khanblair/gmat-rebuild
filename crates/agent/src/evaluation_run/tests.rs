use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use app_core::actions::ActionSession;
use app_core::audit::{AuditLog, RotationConfig};

use std::time::Duration;

use super::{WindDownGuard, handle_approval};
use crate::approval_desk::Answer;
use crate::{ActionTools, ApprovalDesk, StopHandle};

#[tokio::test]
async fn dropped_evaluation_stops_its_turn_and_cancels_waits() {
    let (root, session) = empty_session("dropped");
    let desk = ApprovalDesk::new();
    let stop = StopHandle::new();
    let tools = Arc::new(ActionTools::new(
        session.agent_handle(),
        desk.clone(),
        stop.clone(),
    ));
    let mut waiter = desk.wait_for("req-open");
    // The evaluation future never finishes; the timeout drops it.
    let evaluation = async {
        let _guard = WindDownGuard::new(Arc::clone(&session), desk.clone(), stop.clone(), tools);
        std::future::pending::<()>().await;
    };
    let timed_out = tokio::time::timeout(Duration::from_millis(20), evaluation).await;
    assert!(
        timed_out.is_err(),
        "the evaluation should have been dropped"
    );
    assert!(stop.is_stopped(), "a dropped evaluation must stop its turn");
    assert!(
        matches!(waiter.try_recv(), Ok(Answer::Cancelled(_))),
        "a dropped evaluation must cancel the approval waits"
    );
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn disarmed_guard_leaves_the_turn_to_the_normal_wind_down() {
    let (root, session) = empty_session("disarmed");
    let desk = ApprovalDesk::new();
    let stop = StopHandle::new();
    let tools = Arc::new(ActionTools::new(
        session.agent_handle(),
        desk.clone(),
        stop.clone(),
    ));
    let mut guard = WindDownGuard::new(Arc::clone(&session), desk.clone(), stop.clone(), tools);
    guard.disarm();
    drop(guard);
    assert!(!stop.is_stopped(), "a disarmed guard does nothing on drop");
    let _ = fs::remove_dir_all(&root);
}

/// An empty action session in a fresh folder. The caller removes the folder.
fn empty_session(label: &str) -> (PathBuf, Arc<ActionSession>) {
    let root = env::temp_dir().join(format!("gmat-eval-run-{label}-{}", std::process::id()));
    fs::create_dir_all(&root).expect("create test root");
    let audit =
        AuditLog::open(root.join("audit.jsonl"), RotationConfig::default()).expect("audit log");
    let session = ActionSession::new(&root, Arc::new(audit)).expect("session");
    (root, Arc::new(session))
}

#[tokio::test]
async fn unknown_request_id_is_refused_and_the_evaluation_goes_on() {
    let (root, session) = empty_session("unknown");
    let desk = ApprovalDesk::new();
    // The agent is waiting on this id; the refusal must reach it.
    let mut waiter = desk.wait_for("req-unknown");
    let mut records = Vec::new();

    let result = handle_approval(&session, &desk, "req-unknown", &mut records).await;

    assert!(result.is_ok(), "an unknown id must not end the evaluation");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].request_id, "req-unknown");
    assert_eq!(records[0].risk, None);
    assert_eq!(
        records[0].decision,
        "refused: request id is not pending in the session"
    );
    assert!(
        matches!(waiter.try_recv(), Ok(Answer::Rejected(_))),
        "the waiting agent must be told it was refused"
    );
    let _ = fs::remove_dir_all(&root);
}
