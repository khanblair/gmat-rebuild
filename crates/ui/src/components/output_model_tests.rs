use super::*;

fn sample_runs() -> Vec<RunRecord> {
    vec![
        RunRecord {
            id: "run-1".to_owned(),
            mission_name: "Hohmann.script".to_owned(),
            started_at: "2026-12-22T10:00:00Z".to_owned(),
            outcome: RunOutcome::Completed,
            reason: None,
            files: vec![RunOutputFile {
                id: "f1".to_owned(),
                name: "ReportFile1.txt".to_owned(),
                kind: RunOutputFileKind::Report,
            }],
        },
        RunRecord {
            id: "run-2".to_owned(),
            mission_name: "Target.script".to_owned(),
            started_at: "2026-12-22T12:00:00Z".to_owned(),
            outcome: RunOutcome::NotConverged,
            reason: Some("Apogee off by 120 km".to_owned()),
            files: vec![
                RunOutputFile {
                    id: "f2".to_owned(),
                    name: "OrbitPlot".to_owned(),
                    kind: RunOutputFileKind::Plot,
                },
                RunOutputFile {
                    id: "f3".to_owned(),
                    name: "Summary.txt".to_owned(),
                    kind: RunOutputFileKind::Report,
                },
            ],
        },
    ]
}

#[test]
fn only_completed_outcome_is_success() {
    for outcome in RunOutcome::ALL {
        if *outcome == RunOutcome::Completed {
            assert!(outcome.is_success());
            assert_eq!(outcome.icon(), LucideIcon::CircleCheck);
        } else {
            assert!(
                !outcome.is_success(),
                "{outcome:?} must not look like success"
            );
            assert_ne!(outcome.icon(), LucideIcon::CircleCheck);
        }
        assert!(!outcome.label().is_empty());
    }
}

#[test]
fn runs_are_sorted_newest_first() {
    let runs = sample_runs();
    let sorted = sorted_runs_newest_first(&runs);
    assert_eq!(sorted[0].id, "run-2");
    assert_eq!(sorted[1].id, "run-1");
}

#[test]
fn flatten_respects_expanded_state_and_reason() {
    let runs = sample_runs();
    let mut expanded = BTreeSet::new();
    expanded.insert("run-2".to_owned());

    let rows = flatten_output_rows(&runs, &expanded);
    assert_eq!(rows.len(), 4);
    assert!(matches!(
        &rows[0],
        OutputTreeRow::Run {
            run_id,
            reason: Some(reason),
            expanded: true,
            ..
        } if run_id == "run-2" && reason == "Apogee off by 120 km"
    ));
    assert!(matches!(
        &rows[1],
        OutputTreeRow::File { file_id, .. } if file_id == "f2"
    ));
    assert!(matches!(
        &rows[2],
        OutputTreeRow::File { file_id, .. } if file_id == "f3"
    ));
    assert!(matches!(
        &rows[3],
        OutputTreeRow::Run {
            run_id,
            reason: None,
            expanded: false,
            ..
        } if run_id == "run-1"
    ));
}

#[test]
fn query_keeps_matching_runs_and_files_and_expands_them() {
    let runs = sample_runs();
    let none = BTreeSet::new();
    let by_file = flatten_output_rows_matching(&runs, "orbitplot");
    assert_eq!(by_file.len(), 2, "run-2 and its matching plot only");
    assert!(
        matches!(&by_file[0], OutputTreeRow::Run { run_id, expanded: true, .. } if run_id == "run-2")
    );
    assert!(matches!(&by_file[1], OutputTreeRow::File { name, .. } if name == "OrbitPlot"));
    let by_run = flatten_output_rows_matching(&runs, "TARGET");
    assert_eq!(
        by_run.len(),
        3,
        "a run that matches by name keeps all its files"
    );
    assert!(flatten_output_rows_matching(&runs, "nothing-here").is_empty());
    assert_eq!(
        flatten_output_rows_matching(&runs, "  ").len(),
        flatten_output_rows(&runs, &none).len(),
        "a blank query changes nothing"
    );
}

fn run_with_logs() -> Vec<RunRecord> {
    vec![RunRecord {
        id: "run-3".to_owned(),
        mission_name: "Logged.script".to_owned(),
        started_at: "2026-12-23T16:12:05.123Z".to_owned(),
        outcome: RunOutcome::Completed,
        reason: None,
        files: vec![
            RunOutputFile {
                id: "f10".to_owned(),
                name: "report.txt".to_owned(),
                kind: RunOutputFileKind::Report,
            },
            RunOutputFile {
                id: "f11".to_owned(),
                name: "GmatLog.txt".to_owned(),
                kind: RunOutputFileKind::Log,
            },
            RunOutputFile {
                id: "f12".to_owned(),
                name: "engine.log".to_owned(),
                kind: RunOutputFileKind::Log,
            },
        ],
    }]
}

#[test]
fn log_files_fold_under_one_logs_row_below_the_other_files() {
    let runs = run_with_logs();
    let mut expanded = BTreeSet::new();
    expanded.insert("run-3".to_owned());
    let rows = flatten_output_rows(&runs, &expanded);
    assert_eq!(rows.len(), 3, "run, report, and one folded Logs row");
    assert!(matches!(
        &rows[1],
        OutputTreeRow::File { file_id, .. } if file_id == "f10"
    ));
    assert!(matches!(
        &rows[2],
        OutputTreeRow::Logs { run_id, count: 2, expanded: false } if run_id == "run-3"
    ));

    expanded.insert(logs_key("run-3"));
    let rows = flatten_output_rows(&runs, &expanded);
    assert_eq!(rows.len(), 5, "toggling Logs shows both log files");
    assert!(matches!(
        &rows[3],
        OutputTreeRow::File { file_id, kind: RunOutputFileKind::Log, .. } if file_id == "f11"
    ));
    assert!(matches!(
        &rows[4],
        OutputTreeRow::File { file_id, .. } if file_id == "f12"
    ));
}

#[test]
fn search_that_matches_a_log_file_shows_it_unfolded() {
    let runs = run_with_logs();
    let rows = flatten_output_rows_matching(&runs, "engine");
    assert_eq!(rows.len(), 3, "run, Logs row, and the matching log only");
    assert!(matches!(
        &rows[1],
        OutputTreeRow::Logs {
            count: 1,
            expanded: true,
            ..
        }
    ));
    assert!(matches!(
        &rows[2],
        OutputTreeRow::File { name, .. } if name == "engine.log"
    ));
}

#[test]
fn run_without_log_files_has_no_logs_row() {
    let runs = sample_runs();
    let mut expanded = BTreeSet::new();
    expanded.insert("run-2".to_owned());
    let rows = flatten_output_rows(&runs, &expanded);
    assert!(
        !rows
            .iter()
            .any(|row| matches!(row, OutputTreeRow::Logs { .. }))
    );
}

#[test]
fn run_row_without_reason_is_one_row_high() {
    let runs = sample_runs();
    let rows = flatten_output_rows(&runs, &BTreeSet::new());
    assert!(matches!(
        &rows[1],
        OutputTreeRow::Run { run_id, reason: None, .. } if run_id == "run-1"
    ));
    assert_eq!(rows[1].height_px(), 26.0);
    assert!(matches!(
        &rows[0],
        OutputTreeRow::Run {
            reason: Some(_),
            ..
        }
    ));
    assert_eq!(rows[0].height_px(), 40.0, "a reason adds a second line");
}

#[test]
fn blank_reason_is_dropped() {
    let mut runs = sample_runs();
    runs[0].reason = Some("   ".to_owned());
    let rows = flatten_output_rows(&runs, &BTreeSet::new());
    assert!(matches!(
        &rows[1],
        OutputTreeRow::Run { run_id, reason: None, .. } if run_id == "run-1"
    ));
}
