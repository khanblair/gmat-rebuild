use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use engine_client::{CheckError, LaunchConfig, pre_run_check};

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE and runs a real host under sandbox-exec"]
fn live_pre_run_check_lists_python_call_in_fixture() {
    let host_bin = PathBuf::from(env::var("GMAT_HOST").expect("GMAT_HOST must be set"));
    let engine_dir = PathBuf::from(env::var("GMAT_ENGINE").expect("GMAT_ENGINE must be set"));
    let mission_script =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/check-python.script");

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let out_dir = env::temp_dir().join(format!("gmat-live-check-{nanos}"));
    fs::create_dir_all(&out_dir).unwrap();

    let config = LaunchConfig::new(host_bin, engine_dir, mission_script, out_dir.clone(), true);
    let got = pre_run_check(&config, Duration::from_secs(60));
    let _ = fs::remove_dir_all(&out_dir);

    let report = match got {
        Ok(report) => report,
        Err(CheckError::LoadError { message, lines }) => {
            panic!(
                "fixture must load now, but the host reported a load error at {lines:?}: {message}"
            )
        }
        Err(other) => panic!("pre-run check failed: {other}"),
    };
    assert!(
        report
            .python_calls
            .iter()
            .any(|call| call.kind == "python" && call.name == "hostile.run"),
        "report must list the Python call from the fixture: {report:?}"
    );
}
