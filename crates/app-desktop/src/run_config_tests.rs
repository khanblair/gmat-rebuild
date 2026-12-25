//! Unit tests for `run_config` validation, outcome mapping, and message bounding.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use app_core::runs::{RunOutcome as CoreOutcome, RunRecord};
use ui::components::{EngineMessage, MessageLevel, RunOutcome, RunPhase};

use crate::run_config::{
    MAX_MESSAGES_PER_RUN, bound_messages, bundled_engine_paths, map_outcome, map_run_status,
    messages_from_record, validate_engine_config,
};

#[test]
fn bundled_engine_paths_point_into_the_app_bundle() {
    let exe = Path::new("/Applications/Periapsis.app/Contents/MacOS/periapsis");
    let (host, engine) = bundled_engine_paths(exe).expect("app bundle layout");
    assert_eq!(
        host,
        PathBuf::from("/Applications/Periapsis.app/Contents/Resources/engine-host")
    );
    assert_eq!(
        engine,
        PathBuf::from("/Applications/Periapsis.app/Contents/Resources/gmat")
    );
    let dev_binary = Path::new("/Users/dev/gmat-rebuild/target/debug/app-desktop");
    assert!(
        bundled_engine_paths(dev_binary).is_none(),
        "a development binary has no bundled engine"
    );
    assert!(bundled_engine_paths(Path::new("/usr/bin/periapsis")).is_none());
}

#[test]
fn missing_or_wrong_engine_settings_name_the_setting() {
    let err = validate_engine_config(None, None).expect_err("missing host");
    assert!(err.contains("GMAT_HOST"), "got: {err}");

    let temp = env::temp_dir().join(format!("gmat-desktop-cfg-{}", std::process::id()));
    let _ = fs::create_dir_all(&temp);
    let host = temp.join("fake-host");
    fs::write(&host, "bin").expect("write host");

    let err = validate_engine_config(Some(&host.clone().into_os_string()), None)
        .expect_err("missing engine");
    assert!(err.contains("GMAT_ENGINE"), "got: {err}");

    let err = validate_engine_config(
        Some(&temp.clone().into_os_string()),
        Some(&temp.clone().into_os_string()),
    )
    .expect_err("host is dir");
    assert!(err.contains("GMAT_HOST"), "got: {err}");

    let err = validate_engine_config(
        Some(&host.clone().into_os_string()),
        Some(&host.clone().into_os_string()),
    )
    .expect_err("engine is file");
    assert!(err.contains("GMAT_ENGINE"), "got: {err}");

    let ok = validate_engine_config(
        Some(&host.into_os_string()),
        Some(&temp.clone().into_os_string()),
    )
    .expect("valid paths");
    assert!(ok.engine.is_dir());
    let _ = fs::remove_dir_all(&temp);
}

#[test]
fn bound_messages_caps_length_and_adds_summary() {
    let items: Vec<EngineMessage> = (0..250)
        .map(|i| EngineMessage {
            level: MessageLevel::Info,
            text: format!("msg {i}"),
            line: None,
            time: None,
        })
        .collect();
    let bounded = bound_messages(items, MAX_MESSAGES_PER_RUN);
    assert_eq!(bounded.len(), MAX_MESSAGES_PER_RUN);
    assert!(
        bounded
            .last()
            .expect("summary")
            .text
            .contains("Showing 199 of 250")
    );
}

#[test]
fn map_outcome_never_treats_none_or_non_converged_as_completed() {
    assert_eq!(
        map_outcome(Some(CoreOutcome::Completed)),
        RunOutcome::Completed
    );
    assert_eq!(map_outcome(None), RunOutcome::RunError);
    assert_eq!(
        map_outcome(Some(CoreOutcome::NotConverged)),
        RunOutcome::NotConverged
    );
    assert_eq!(
        map_outcome(Some(CoreOutcome::Unverified)),
        RunOutcome::Unverified
    );
}

#[test]
fn maps_not_converged_record_and_load_error_lines_cleanly() {
    let not_converged: RunRecord = serde_json::from_value(serde_json::json!({
        "id": "r1",
        "mission": "Hohmann.script",
        "script_sha256": "abc",
        "engine_version": "R2026a",
        "state": "ended",
        "outcome": "not-converged",
        "started": "2026-12-22T10:00:00Z",
        "ended": "2026-12-22T10:00:02Z",
        "solver_results": [{
            "name": "DC1",
            "status": "not-converged",
            "source": "engine-status"
        }],
        "solver_results_dropped": 0,
        "load_errors": [],
        "reason": null,
        "engine_status": 1,
        "plot_points_dropped": 0
    }))
    .expect("record json");

    let status = map_run_status(
        &not_converged,
        false,
        Some(Duration::from_secs(2)),
        None,
        None,
    );
    assert_eq!(status.phase, RunPhase::Ended(RunOutcome::NotConverged));
    assert!(!RunOutcome::NotConverged.is_success());
    assert_eq!(status.cleaned_detail(), Some("Did not converge: DC1."));

    let load_err: RunRecord = serde_json::from_value(serde_json::json!({
        "id": "r2",
        "mission": "Bad.script",
        "script_sha256": "abc",
        "engine_version": null,
        "state": "ended",
        "outcome": "load-error",
        "started": "2026-12-22T10:00:00Z",
        "ended": "2026-12-22T10:00:01Z",
        "solver_results": [],
        "solver_results_dropped": 0,
        "load_errors": [{
            "message": "Unknown Sat",
            "lines": [12, 18]
        }],
        "reason": null,
        "engine_status": 0,
        "plot_points_dropped": 0
    }))
    .expect("load error json");

    let msgs = messages_from_record(&load_err, false, None);
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0].line, Some(12));
    assert_eq!(msgs[1].line, Some(18));
    assert_eq!(msgs[0].level, MessageLevel::Error);
}

#[test]
fn prioritizes_load_errors_over_many_solver_messages_when_bounding() {
    let solvers: Vec<serde_json::Value> = (0..300)
        .map(|i| {
            serde_json::json!({
                "name": format!("S{i}"),
                "status": "converged",
                "source": "engine-status"
            })
        })
        .collect();
    let record: RunRecord = serde_json::from_value(serde_json::json!({
        "id": "r3",
        "mission": "Many.script",
        "script_sha256": "abc",
        "engine_version": "R2026a",
        "state": "ended",
        "outcome": "load-error",
        "started": "2026-12-22T10:00:00Z",
        "ended": "2026-12-22T10:00:01Z",
        "solver_results": solvers,
        "solver_results_dropped": 4,
        "load_errors": [{ "message": "Missing include", "lines": [7] }],
        "reason": null,
        "engine_status": 0,
        "plot_points_dropped": 0
    }))
    .expect("many record json");

    let msgs = messages_from_record(&record, false, None);
    assert_eq!(msgs.len(), MAX_MESSAGES_PER_RUN);
    assert_eq!(msgs[0].level, MessageLevel::Error);
    assert_eq!(msgs[0].line, Some(7));
    assert!(msgs.last().expect("summary").text.contains("omitted"));
}

#[test]
fn ended_record_without_outcome_marks_reason_as_error() {
    let record: RunRecord = serde_json::from_value(serde_json::json!({
        "id": "r4",
        "mission": "Crash.script",
        "script_sha256": "abc",
        "engine_version": null,
        "state": "ended",
        "outcome": null,
        "started": "2026-12-22T10:00:00Z",
        "ended": "2026-12-22T10:00:01Z",
        "solver_results": [],
        "solver_results_dropped": 0,
        "load_errors": [],
        "reason": "Host exited unexpectedly",
        "engine_status": null,
        "plot_points_dropped": 0
    }))
    .expect("no-outcome record");

    let status = map_run_status(&record, false, None, None, None);
    assert_eq!(status.phase, RunPhase::Ended(RunOutcome::RunError));
    let msgs = messages_from_record(&record, false, None);
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].level, MessageLevel::Error);
    assert_eq!(msgs[0].text, "Host exited unexpectedly");
}

#[test]
fn non_live_non_ended_record_maps_to_run_error_with_follow_error() {
    let record: RunRecord = serde_json::from_value(serde_json::json!({
        "id": "r5",
        "mission": "Lost.script",
        "script_sha256": "abc",
        "engine_version": null,
        "state": "running",
        "outcome": null,
        "started": "2026-12-22T10:00:00Z",
        "ended": null,
        "solver_results": [],
        "solver_results_dropped": 0,
        "load_errors": [],
        "reason": null,
        "engine_status": null,
        "plot_points_dropped": 0
    }))
    .expect("running record");

    let status = map_run_status(&record, false, None, Some("Could not save record"), None);
    assert_eq!(status.phase, RunPhase::Ended(RunOutcome::RunError));
    assert_eq!(status.cleaned_detail(), Some("Could not save record"));
    assert!(status.phase.controls().run.enabled);
}
