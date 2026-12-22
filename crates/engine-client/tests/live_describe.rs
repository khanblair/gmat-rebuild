use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use engine_client::{LaunchConfig, describe};

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE and runs a real host under sandbox-exec"]
fn live_describe_lists_spacecraft_sma_and_propagate_command() {
    let host_bin = PathBuf::from(env::var("GMAT_HOST").expect("GMAT_HOST must be set"));
    let engine_dir = PathBuf::from(env::var("GMAT_ENGINE").expect("GMAT_ENGINE must be set"));
    let mission_script =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/check-clean.script");

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let out_dir = env::temp_dir().join(format!("gmat-live-describe-{nanos}"));
    fs::create_dir_all(&out_dir).unwrap();

    let config = LaunchConfig::new(host_bin, engine_dir, mission_script, out_dir.clone(), true);
    let got = describe(&config, Duration::from_secs(60));
    let _ = fs::remove_dir_all(&out_dir);

    let report = got.expect("describe must succeed against the real engine");
    let spacecraft = report
        .resource_types
        .iter()
        .find(|resource| resource.name == "Spacecraft")
        .expect("Spacecraft must be a creatable resource type");
    assert!(
        spacecraft.fields.iter().any(|field| field.name == "SMA"),
        "Spacecraft must have an SMA field: {:?}",
        spacecraft.fields
    );
    assert!(
        report.commands.iter().any(|name| name == "Propagate"),
        "Propagate must be a mission command"
    );
}
