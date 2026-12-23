//! Asks the real run host for the command summaries of `simple.script`. Ignored: needs a built
//! host and engine. Run by hand with `GMAT_HOST` and `GMAT_ENGINE` set.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use app_core::run_registry::RunRegistry;
use app_core::run_store::RunStore;

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE and runs the engine under sandbox-exec"]
fn simple_run_has_a_propagate_state_in_its_summary() {
    let host_bin = PathBuf::from(env::var("GMAT_HOST").expect("GMAT_HOST must be set"));
    let engine_dir = PathBuf::from(env::var("GMAT_ENGINE").expect("GMAT_ENGINE must be set"));
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is after 1970")
        .as_nanos();
    let workspace = env::temp_dir().join(format!("gmat-live-summary-{nanos}"));
    fs::create_dir_all(&workspace).expect("create workspace");
    let workspace = fs::canonicalize(&workspace).expect("canonical workspace");
    fs::copy(
        fixtures.join("simple.script"),
        workspace.join("simple.script"),
    )
    .expect("copy fixture");

    let store = Arc::new(RunStore::open(&workspace).expect("open store"));
    let registry = RunRegistry::new(store, Some(host_bin), Some(engine_dir));
    let inspection = registry.inspect("simple.script").expect("inspect mission");
    let run_id = registry.start(inspection).expect("start run");

    let deadline = Instant::now() + Duration::from_secs(300);
    while registry.status(&run_id).expect("run status").live {
        assert!(
            Instant::now() < deadline,
            "run {run_id} did not end in time"
        );
        thread::sleep(Duration::from_millis(100));
    }

    let summaries = registry
        .command_summaries(&run_id, "EarthMJ2000Eq")
        .expect("command summaries");
    let _ = fs::remove_dir_all(&workspace);

    assert!(!summaries.commands.is_empty(), "the run has commands");
    assert!(!summaries.commands_truncated);
    let propagate = summaries
        .commands
        .iter()
        .find(|command| command.command_type == "Propagate")
        .expect("a Propagate command");
    assert!(
        propagate.summary.contains("EarthMJ2000Eq"),
        "state text in the requested system: {}",
        propagate.summary
    );
}
