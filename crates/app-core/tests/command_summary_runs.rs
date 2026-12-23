//! Which run's host is kept for command summaries, and when it closes. Uses the action session
//! with a fake run host (no engine). Answer and paging tests are in command_summary.rs.

mod summary_support;

use std::sync::atomic::Ordering;

use serde_json::json;
use summary_support::{
    FakeLauncher, TestEnv, end_run, host, session, start_run, summary_call, wait_for_close,
};

#[test]
fn second_run_closes_the_first_runs_kept_host() {
    let env = TestEnv::new("second");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let first = start_run(&session, &agent);
    end_run(&launcher, 0, &agent, &first);
    assert!(summary_call(&agent, json!({ "run_id": first })).is_ok());
    assert!(!host(&launcher, 0).dropped.load(Ordering::SeqCst));

    let second = start_run(&session, &agent);
    assert!(
        host(&launcher, 0).dropped.load(Ordering::SeqCst),
        "first host closed"
    );
    let err = summary_call(&agent, json!({ "run_id": first })).expect_err("first host gone");
    assert!(
        err.to_string().contains("Run the mission again"),
        "got: {err}"
    );
    end_run(&launcher, 1, &agent, &second);
}

#[test]
fn an_older_host_closes_when_a_newer_run_has_started() {
    let env = TestEnv::new("older");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    // The second run starts while the first is still live: the window the review found.
    let first = start_run(&session, &agent);
    let second = start_run(&session, &agent);
    end_run(&launcher, 0, &agent, &first);
    wait_for_close(&host(&launcher, 0).dropped);
    let err = summary_call(&agent, json!({ "run_id": first })).expect_err("older host gone");
    assert!(
        err.to_string().contains("Run the mission again"),
        "got: {err}"
    );
    end_run(&launcher, 1, &agent, &second);
    assert!(summary_call(&agent, json!({ "run_id": second })).is_ok());
}

#[test]
fn closing_the_kept_host_works_while_a_handle_still_holds_the_registry() {
    let env = TestEnv::new("close");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);
    end_run(&launcher, 0, &agent, &run_id);
    assert!(summary_call(&agent, json!({ "run_id": run_id })).is_ok());
    session.close_kept_run_host();
    // `agent` still holds the registry, so only the explicit close can have closed the host.
    wait_for_close(&host(&launcher, 0).dropped);
    let err = summary_call(&agent, json!({ "run_id": run_id })).expect_err("closed");
    assert!(
        err.to_string().contains("Run the mission again"),
        "got: {err}"
    );
}

#[test]
fn ending_the_session_closes_the_kept_host() {
    let env = TestEnv::new("drop");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);
    end_run(&launcher, 0, &agent, &run_id);
    drop(agent);
    drop(session);
    assert!(host(&launcher, 0).dropped.load(Ordering::SeqCst));
}
