//! A missing or unloadable Python gets the plain sentence after GMAT's own message, in the load
//! error, the run's reason and the log.

use std::path::Path;

use app_core::runs::{RunRecord, RunTracker};
use app_core::script_facts::ScriptFacts;
use app_core::{PYTHON_HINT, with_python_hint};
use engine_client::{RunEnd, RunEvent};
use engine_protocol::{EndStatus, LoadErrorFrame, LogFrame};

const PYTHON_CALL: &str = "Create Spacecraft Sat;\nBeginMissionSequence;\nPython.Mod.Fn(Sat);\n";
const GMAT_CREATE_MESSAGE: &str = r#"Cannot create a Command type "CallPythonFunction""#;
const PLUGIN_MESSAGE: &str =
    r#"*** Error loading "libPythonInterface_py313": GMAT could not load the Python interface."#;

fn tracker() -> RunTracker {
    let facts = ScriptFacts::analyze(
        Path::new("/mission"),
        Path::new("/mission/main.script"),
        PYTHON_CALL.as_bytes(),
    );
    let record = RunRecord::queued(
        "20260101000000000-0002".to_string(),
        "main.script".to_string(),
        "hash".to_string(),
        "2026-01-01T00:00:00.000Z".to_string(),
    );
    RunTracker::new(record, facts)
}

#[test]
fn load_error_keeps_gmat_message_and_adds_the_sentence() {
    let mut run = tracker();
    run.apply(&RunEvent::LoadError(LoadErrorFrame {
        message: GMAT_CREATE_MESSAGE.to_string(),
        lines: vec![3],
    }));
    let message = &run.snapshot().load_errors[0].message;
    assert!(message.starts_with(GMAT_CREATE_MESSAGE), "{message}");
    assert!(message.ends_with(PYTHON_HINT), "{message}");
    assert!(message.contains("Python 3.9 to 3.14"));
    assert!(message.contains("scripts/build-engine"));
}

#[test]
fn run_reason_about_python_gets_the_sentence() {
    let mut run = tracker();
    run.apply(&RunEvent::Ended(RunEnd {
        status: EndStatus::LoadError,
        engine_status: None,
        plot_points_dropped: 0,
        reason: Some(GMAT_CREATE_MESSAGE.to_string()),
    }));
    let reason = run.snapshot().reason.expect("reason kept");
    assert_eq!(reason, with_python_hint(GMAT_CREATE_MESSAGE));
    assert!(reason.contains(PYTHON_HINT));
}

#[test]
fn failed_plugin_log_line_is_followed_by_the_sentence() {
    let mut run = tracker();
    run.apply(&RunEvent::Log(LogFrame {
        text: PLUGIN_MESSAGE.to_string(),
    }));
    let texts: Vec<String> = run
        .messages(0)
        .messages
        .into_iter()
        .map(|message| message.text)
        .collect();
    assert_eq!(
        texts,
        vec![PLUGIN_MESSAGE.to_string(), PYTHON_HINT.to_string()]
    );
}

#[test]
fn other_load_errors_are_unchanged() {
    let mut run = tracker();
    run.apply(&RunEvent::LoadError(LoadErrorFrame {
        message: "Unknown command".to_string(),
        lines: vec![2],
    }));
    assert_eq!(run.snapshot().load_errors[0].message, "Unknown command");
}
