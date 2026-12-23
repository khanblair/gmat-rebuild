use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn parses_run_options() {
    let command = parse_args([
        "run".to_string(),
        "mission.script".to_string(),
        "--workspace".to_string(),
        "workspace".to_string(),
        "--host".to_string(),
        "host".to_string(),
        "--engine".to_string(),
        "engine".to_string(),
        "--gmat".to_string(),
        "install".to_string(),
        "--timeout".to_string(),
        "12".to_string(),
        "--json".to_string(),
    ])
    .expect("arguments should parse");
    assert_eq!(
        command,
        Command::Run(RunOptions {
            mission: PathBuf::from("mission.script"),
            workspace: Some(PathBuf::from("workspace")),
            host: Some(PathBuf::from("host")),
            engine: Some(PathBuf::from("engine")),
            gmat: Some(PathBuf::from("install")),
            timeout: Some(Duration::from_secs(12)),
            json: true,
        })
    );
}

#[test]
fn every_outcome_has_the_documented_exit_code() {
    let cases = [
        (RunOutcome::Completed, 0),
        (RunOutcome::Unverified, 3),
        (RunOutcome::NotConverged, 4),
        (RunOutcome::LoadError, 5),
        (RunOutcome::RunError, 6),
        (RunOutcome::Stopped, 7),
    ];
    for (outcome, expected) in cases {
        assert_eq!(exit_code(Some(outcome)), expected, "{outcome:?}");
    }
    assert_eq!(exit_code(None), 6);
}

#[test]
fn oversized_timeout_is_a_usage_error() {
    let error = parse_args(
        ["run", "mission.script", "--timeout", "18446744073709551615"].map(String::from),
    )
    .expect_err("timeout must be refused");
    assert!(error.to_string().contains("--timeout is too large"));
}

#[test]
fn refuses_a_mission_outside_the_workspace() {
    let root = test_directory("outside");
    let workspace = root.join("workspace");
    let outside = root.join("outside.script");
    fs::create_dir_all(&workspace).expect("create workspace");
    fs::write(&outside, "BeginMissionSequence;\n").expect("create mission");

    let error =
        resolve_mission(&outside, Some(&workspace)).expect_err("must refuse outside mission");
    assert!(error.to_string().contains("outside workspace"));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn renders_solver_results_and_load_error_lines() {
    let mut record = RunRecord::queued(
        "run-1".to_string(),
        "mission.script".to_string(),
        "hash".to_string(),
        "started".to_string(),
    );
    record.outcome = Some(RunOutcome::LoadError);
    record.solver_results = serde_json::from_str(
        r#"[{"name":"DC\u001b","status":"not-converged","source":"engine-status"}]"#,
    )
    .expect("solver result JSON should decode");
    record.load_errors = serde_json::from_str(r#"[{"message":"bad\nscript","lines":[2,4]}]"#)
        .expect("load error JSON should decode");
    record.reason = Some("why\u{1b}".to_string());
    let rendered = render_text(&record, Path::new("output"));
    assert!(rendered.contains("solver: DC : not-converged (engine-status)"));
    assert!(rendered.contains("load error (line 2, 4): bad script"));
    assert!(rendered.contains("reason: why"));
    assert!(!rendered.contains('\u{1b}'));
}

fn test_directory(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is after 1970")
        .as_nanos();
    env::temp_dir().join(format!("app-cli-{label}-{}-{nanos}", std::process::id()))
}
