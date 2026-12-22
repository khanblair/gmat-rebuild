use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use engine_client::{LaunchConfig, RunEvent, RunHost};
use engine_protocol::EndStatus;
use futures::StreamExt;
use futures::executor::block_on;

#[test]
#[ignore = "requires GMAT_HOST, GMAT_ENGINE, GMAT_MISSION and runs under sandbox-exec"]
fn live_host_runs_mission_under_sandbox() {
    let host_bin = PathBuf::from(env::var("GMAT_HOST").expect("GMAT_HOST must be set"));
    let engine_dir = PathBuf::from(env::var("GMAT_ENGINE").expect("GMAT_ENGINE must be set"));
    let mission_script = PathBuf::from(env::var("GMAT_MISSION").expect("GMAT_MISSION must be set"));

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let run_dir = env::temp_dir().join(format!("gmat-live-host-{nanos}"));
    fs::create_dir_all(&run_dir).unwrap();

    let config = LaunchConfig::new(host_bin, engine_dir, mission_script, run_dir.clone(), true);
    let (host, mut rx) = RunHost::spawn(&config).unwrap();
    host.run().unwrap();

    let mut final_end = None;
    block_on(async {
        while let Some(event) = rx.next().await {
            if let RunEvent::Ended(end) = event {
                final_end = Some(end);
            }
        }
    });

    let _ = fs::remove_dir_all(&run_dir);
    let end = final_end.expect("expected final Ended event");
    assert_eq!(end.status, EndStatus::Completed, "run ended: {end:?}");
}
