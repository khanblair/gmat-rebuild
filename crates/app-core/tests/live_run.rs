//! Runs the fixtures through the real run host, sandboxed. Ignored: needs a built
//! host and engine. Run by hand with `GMAT_HOST` and `GMAT_ENGINE` set.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use app_core::run_store::{RunStore, follow};
use app_core::runs::{RunOutcome, RunTracker};
use engine_client::{LaunchConfig, RunHost};
use engine_protocol::PlotKind;

/// Gives each workspace of this file its own folder name.
static WORKSPACE_COUNTER: AtomicU64 = AtomicU64::new(0);

const FIXTURES: &[(&str, RunOutcome)] = &[
    ("target-converges.script", RunOutcome::Completed),
    ("target-not-converged.script", RunOutcome::NotConverged),
    ("repeated-target-hidden.script", RunOutcome::NotConverged),
    ("load-error.script", RunOutcome::LoadError),
    ("deleted-plot.script", RunOutcome::Unverified),
];

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE and runs the engine under sandbox-exec"]
fn fixtures_end_with_the_expected_outcome() {
    let host_bin = PathBuf::from(env::var("GMAT_HOST").expect("GMAT_HOST must be set"));
    let engine_dir = PathBuf::from(env::var("GMAT_ENGINE").expect("GMAT_ENGINE must be set"));
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is after 1970")
        .as_nanos();
    let workspace = env::temp_dir().join(format!("gmat-live-run-{nanos}"));
    fs::create_dir_all(&workspace).expect("create workspace");
    let workspace = fs::canonicalize(&workspace).expect("canonical workspace");

    for entry in fs::read_dir(&fixtures).expect("read fixtures") {
        let entry = entry.expect("fixture entry");
        if entry.path().is_dir() {
            continue; // fixtures of other checks
        }
        fs::copy(entry.path(), workspace.join(entry.file_name())).expect("copy fixture");
    }

    let store = RunStore::open(&workspace).expect("open store");
    let mut failures = Vec::new();
    for (name, expected) in FIXTURES {
        let prepared = store.create(name).expect("create run");
        let config = LaunchConfig::new(
            host_bin.clone(),
            engine_dir.clone(),
            prepared.mission_path.clone(),
            prepared.output_dir.clone(),
            true,
        );
        let tracker = Mutex::new(RunTracker::new(prepared.record, prepared.facts));
        let (host, receiver) = RunHost::spawn(&config).expect("spawn run host");
        host.run().expect("send run");
        let record = follow(receiver, &tracker, &store).expect("follow run");
        drop(host);
        if record.outcome != Some(*expected) {
            failures.push(format!(
                "{name}: expected {expected:?}, got {:?}",
                record.outcome
            ));
        }
    }

    let _ = fs::remove_dir_all(&workspace);
    assert!(
        failures.is_empty(),
        "outcome mismatches:\n{}",
        failures.join("\n")
    );
}

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE and runs the engine under sandbox-exec"]
fn solver_progress_loop_reports_each_pass_and_final_frame() {
    let host_bin = PathBuf::from(env::var("GMAT_HOST").expect("GMAT_HOST must be set"));
    let engine_dir = PathBuf::from(env::var("GMAT_ENGINE").expect("GMAT_ENGINE must be set"));
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/solver-progress-loop.script");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is after 1970")
        .as_nanos();
    let workspace = env::temp_dir().join(format!("gmat-live-progress-{nanos}"));
    fs::create_dir_all(&workspace).expect("create workspace");
    let workspace = fs::canonicalize(&workspace).expect("canonical workspace");
    fs::copy(&fixture, workspace.join("solver-progress-loop.script")).expect("copy fixture");

    let store = RunStore::open(&workspace).expect("open store");
    let prepared = store
        .create("solver-progress-loop.script")
        .expect("create run");
    let config = LaunchConfig::new(
        host_bin,
        engine_dir,
        prepared.mission_path.clone(),
        prepared.output_dir.clone(),
        true,
    );
    let tracker = Mutex::new(RunTracker::new(prepared.record, prepared.facts));
    let (host, receiver) = RunHost::spawn(&config).expect("spawn run host");
    host.run().expect("send run");
    let record = follow(receiver, &tracker, &store).expect("follow run");
    drop(host);
    let _ = fs::remove_dir_all(&workspace);

    let solver = &record.solver_progress.solvers[0];
    assert!(!solver.frames.is_empty(), "expected solver progress events");
    assert_eq!(
        solver.frames.iter().filter(|frame| frame.is_final).count(),
        2,
        "expected one final frame for each loop pass"
    );
}

/// Runs one plot fixture through the real host. Returns each plot's kind and how many of
/// its points reached the run.
fn plot_points_after_run(fixture_name: &str) -> Vec<(PlotKind, usize)> {
    let host_bin = PathBuf::from(env::var("GMAT_HOST").expect("GMAT_HOST must be set"));
    let engine_dir = PathBuf::from(env::var("GMAT_ENGINE").expect("GMAT_ENGINE must be set"));
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(fixture_name);
    // A counter makes the name unique: the plot tests run in parallel and can start in
    // the same clock step.
    let id = WORKSPACE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is after 1970")
        .as_nanos();
    let workspace = env::temp_dir().join(format!("gmat-live-plots-{nanos}-{id}"));
    fs::create_dir_all(&workspace).expect("create workspace");
    let workspace = fs::canonicalize(&workspace).expect("canonical workspace");
    fs::copy(&fixture, workspace.join(fixture_name)).expect("copy fixture");

    let store = RunStore::open(&workspace).expect("open store");
    let prepared = store.create(fixture_name).expect("create run");
    let config = LaunchConfig::new(
        host_bin,
        engine_dir,
        prepared.mission_path.clone(),
        prepared.output_dir.clone(),
        true,
    );
    let tracker = Mutex::new(RunTracker::new(prepared.record, prepared.facts));
    let (host, receiver) = RunHost::spawn(&config).expect("spawn run host");
    host.run().expect("send run");
    let _record = follow(receiver, &tracker, &store).expect("follow run");
    drop(host);
    let _ = fs::remove_dir_all(&workspace);

    let tracker = tracker.into_inner().expect("tracker lock");
    tracker
        .plots()
        .plots
        .iter()
        .map(|plot| {
            let points = tracker
                .plot_points_after(plot.id, 0)
                .map_or(0, |read| read.points.len());
            (plot.kind, points)
        })
        .collect()
}

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE and runs the engine under sandbox-exec"]
fn ground_track_fixture_sends_ground_track_points() {
    let plots = plot_points_after_run("plot-ground-track.script");
    assert!(
        plots
            .iter()
            .any(|(kind, points)| *kind == PlotKind::GroundTrack && *points > 0),
        "expected ground track points, got {plots:?}"
    );
}

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE and runs the engine under sandbox-exec"]
fn data_display_fixture_sends_data_display_points() {
    let plots = plot_points_after_run("plot-data-display.script");
    assert!(
        plots
            .iter()
            .any(|(kind, points)| *kind == PlotKind::DataDisplay && *points > 0),
        "expected data display points, got {plots:?}"
    );
}

#[test]
fn fixture_list_matches_the_fixture_folder() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    for (name, _) in FIXTURES {
        assert!(fixtures.join(name).is_file(), "missing fixture {name}");
    }
}
