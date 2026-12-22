//! Runs the fixtures through the real run host, sandboxed. Ignored: needs a built
//! host and engine. Run by hand with `GMAT_HOST` and `GMAT_ENGINE` set.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use app_core::run_store::{RunStore, follow};
use app_core::runs::{RunOutcome, RunTracker};
use engine_client::{LaunchConfig, RunHost};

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
fn fixture_list_matches_the_fixture_folder() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    for (name, _) in FIXTURES {
        assert!(fixtures.join(name).is_file(), "missing fixture {name}");
    }
}
