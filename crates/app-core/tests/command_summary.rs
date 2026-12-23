//! `results.command_summary` answers, paging and argument checks, through the action session with
//! a fake run host (no engine). Run lifecycle tests are in command_summary_runs.rs.

mod summary_support;

use app_core::actions::ActionOutput;
use serde_json::json;
use summary_support::{
    Answer, FakeLauncher, TestEnv, command, end_run, host, session, start_run, summary_call,
};

#[test]
fn answer_holds_every_command_with_the_outcome_and_default_system() {
    let env = TestEnv::new("answer");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);
    end_run(&launcher, 0, &agent, &run_id);

    let ActionOutput::ResultsCommandSummary(page) =
        summary_call(&agent, json!({ "run_id": run_id })).expect("summary")
    else {
        panic!("expected a command summary page");
    };
    assert_eq!(page.outcome, Some(app_core::runs::RunOutcome::Completed));
    assert_eq!(page.coordinate_system, "EarthMJ2000Eq");
    assert_eq!(page.command_count, 3);
    assert_eq!(page.commands.len(), 3);
    assert_eq!(page.commands[1].index, 1);
    assert_eq!(page.commands[1].command_type, "Propagate");
    assert_eq!(page.commands[1].summary, "Sat.EarthMJ2000Eq.X = 7000 km");
    assert!(!page.commands[1].text_cut);
    assert!(!page.truncated);
    assert_eq!(page.next_offset, None);
    assert_eq!(
        host(&launcher, 0).requests.lock().unwrap().as_slice(),
        ["EarthMJ2000Eq"]
    );
}

#[test]
fn pages_hold_whole_commands_within_the_limit() {
    let env = TestEnv::new("pages");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);
    end_run(&launcher, 0, &agent, &run_id);
    let big = "x".repeat(30_000);
    *host(&launcher, 0).answer.lock().unwrap() = Answer::Commands(vec![
        command(0, "Propagate", &big),
        command(1, "Propagate", &big),
        command(2, "Propagate", &big),
    ]);

    let ActionOutput::ResultsCommandSummary(first) =
        summary_call(&agent, json!({ "run_id": run_id })).expect("first page")
    else {
        panic!("expected a page");
    };
    assert_eq!(first.commands.len(), 2, "two 30 KB commands fit in 64 KiB");
    assert_eq!(first.next_offset, Some(2));
    assert!(first.truncated);

    let ActionOutput::ResultsCommandSummary(second) =
        summary_call(&agent, json!({ "run_id": run_id, "offset": 2 })).expect("second page")
    else {
        panic!("expected a page");
    };
    assert_eq!(second.commands.len(), 1);
    assert_eq!(second.commands[0].index, 2);
    assert_eq!(second.next_offset, None);

    let ActionOutput::ResultsCommandSummary(tiny) =
        summary_call(&agent, json!({ "run_id": run_id, "limit": 1, "offset": 1 }))
            .expect("tiny page")
    else {
        panic!("expected a page");
    };
    assert_eq!(tiny.commands.len(), 1, "a page always holds one command");
    assert_eq!(tiny.commands[0].index, 1);
    assert_eq!(tiny.next_offset, Some(2));
    assert_eq!(
        host(&launcher, 0).requests.lock().unwrap().len(),
        1,
        "pages of one run and system share one host request"
    );
}

#[test]
fn two_pages_ask_the_host_once_and_another_system_asks_again() {
    let env = TestEnv::new("cache");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);
    end_run(&launcher, 0, &agent, &run_id);
    let big = "x".repeat(30_000);
    *host(&launcher, 0).answer.lock().unwrap() = Answer::Commands(vec![
        command(0, "Propagate", &big),
        command(1, "Propagate", &big),
        command(2, "Propagate", &big),
    ]);
    let ActionOutput::ResultsCommandSummary(first) =
        summary_call(&agent, json!({ "run_id": run_id })).expect("first page")
    else {
        panic!("expected a page");
    };
    let next = first.next_offset.expect("a second page");
    let ActionOutput::ResultsCommandSummary(second) =
        summary_call(&agent, json!({ "run_id": run_id, "offset": next })).expect("second page")
    else {
        panic!("expected a page");
    };
    assert_eq!(second.commands[0].index, 2);
    assert_eq!(host(&launcher, 0).requests.lock().unwrap().len(), 1);

    summary_call(
        &agent,
        json!({ "run_id": run_id, "coordinate_system": "Other" }),
    )
    .expect("other system");
    assert_eq!(host(&launcher, 0).requests.lock().unwrap().len(), 2);
}

#[test]
fn long_command_text_is_cut_and_flagged() {
    let env = TestEnv::new("cut");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);
    end_run(&launcher, 0, &agent, &run_id);
    // "é" is two bytes, so the cut must not split a character.
    let text = "é".repeat(20_000);
    *host(&launcher, 0).answer.lock().unwrap() =
        Answer::Commands(vec![command(0, "Propagate", &text)]);

    let ActionOutput::ResultsCommandSummary(page) =
        summary_call(&agent, json!({ "run_id": run_id })).expect("summary")
    else {
        panic!("expected a page");
    };
    let item = &page.commands[0];
    assert!(item.text_cut);
    assert!(item.summary.len() <= 32 * 1024);
    assert!(text.starts_with(&item.summary));
}

#[test]
fn an_item_of_escaped_text_stays_within_the_item_bound() {
    let env = TestEnv::new("escaped");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);
    end_run(&launcher, 0, &agent, &run_id);
    // Each control byte is six bytes of JSON (\u0001), the worst case for escaping.
    let worst = "\u{1}".repeat(64 * 1024);
    *host(&launcher, 0).answer.lock().unwrap() =
        Answer::Commands(vec![command(0, &"T".repeat(200), &worst)]);

    let ActionOutput::ResultsCommandSummary(page) =
        summary_call(&agent, json!({ "run_id": run_id })).expect("summary")
    else {
        panic!("expected a page");
    };
    let item = &page.commands[0];
    assert!(item.text_cut);
    assert_eq!(
        item.command_type.len(),
        64,
        "type names are cut to 64 bytes"
    );
    let bytes = serde_json::to_vec(item).expect("item json");
    // The item bound from action_summary_types.rs: 6 * (32 KiB + 64 bytes) + 128.
    let bound = 6 * (32 * 1024 + 64) + 128;
    assert!(bytes.len() <= bound, "item JSON is {} bytes", bytes.len());
}

#[test]
fn unknown_run_is_an_error() {
    let env = TestEnv::new("unknown");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let err = summary_call(&agent, json!({ "run_id": "no-such-run" })).expect_err("unknown run");
    assert!(!err.to_string().is_empty());
}

#[test]
fn run_still_going_is_refused_without_asking_the_host() {
    let env = TestEnv::new("going");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);
    let err = summary_call(&agent, json!({ "run_id": run_id })).expect_err("still running");
    assert!(err.to_string().contains("still running"), "got: {err}");
    assert!(host(&launcher, 0).requests.lock().unwrap().is_empty());
    end_run(&launcher, 0, &agent, &run_id);
}

#[test]
fn bad_coordinate_system_is_refused_before_the_host() {
    let env = TestEnv::new("names");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);
    end_run(&launcher, 0, &agent, &run_id);
    let too_long = "A".repeat(65);
    for name in [
        "Earth-MJ2000",
        "",
        "Sat name",
        "Sat;Kill",
        "1Sat",
        too_long.as_str(),
        "é",
    ] {
        let err = summary_call(
            &agent,
            json!({ "run_id": run_id, "coordinate_system": name }),
        )
        .expect_err("bad name");
        assert!(err.to_string().contains("coordinate_system"), "got: {err}");
    }
    assert!(host(&launcher, 0).requests.lock().unwrap().is_empty());

    assert!(
        summary_call(
            &agent,
            json!({ "run_id": run_id, "coordinate_system": "_Sat" })
        )
        .is_ok()
    );
    let longest = "A".repeat(64);
    assert!(
        summary_call(
            &agent,
            json!({ "run_id": run_id, "coordinate_system": longest })
        )
        .is_ok()
    );
}

#[test]
fn bad_limit_is_refused() {
    let env = TestEnv::new("limit");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);
    end_run(&launcher, 0, &agent, &run_id);
    assert!(summary_call(&agent, json!({ "run_id": run_id, "limit": 0 })).is_err());
    assert!(summary_call(&agent, json!({ "run_id": run_id, "limit": 256 * 1024 + 1 })).is_err());
}

#[test]
fn host_refusal_is_reported_with_its_message() {
    let env = TestEnv::new("refused");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);
    end_run(&launcher, 0, &agent, &run_id);
    *host(&launcher, 0).answer.lock().unwrap() =
        Answer::Refused("coordinate system Nope is not defined".to_owned());
    let err = summary_call(
        &agent,
        json!({ "run_id": run_id, "coordinate_system": "Nope" }),
    )
    .expect_err("refused");
    assert!(
        err.to_string()
            .contains("coordinate system Nope is not defined"),
        "got: {err}"
    );
}

#[test]
fn a_host_that_closed_mid_request_says_run_again() {
    let env = TestEnv::new("closed");
    let launcher = FakeLauncher::default();
    let session = session(&env, &launcher);
    let agent = session.agent_handle();
    let run_id = start_run(&session, &agent);
    end_run(&launcher, 0, &agent, &run_id);
    *host(&launcher, 0).answer.lock().unwrap() = Answer::Closed;
    let err = summary_call(&agent, json!({ "run_id": run_id })).expect_err("closed host");
    assert!(
        err.to_string().contains("Run the mission again"),
        "got: {err}"
    );
    // The closed host is forgotten: the next ask says the same without asking the host again.
    *host(&launcher, 0).answer.lock().unwrap() =
        Answer::Commands(summary_support::sample_commands());
    let err = summary_call(&agent, json!({ "run_id": run_id })).expect_err("still gone");
    assert!(
        err.to_string().contains("Run the mission again"),
        "got: {err}"
    );
    assert_eq!(host(&launcher, 0).requests.lock().unwrap().len(), 1);
}
