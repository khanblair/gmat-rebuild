//! Live pre-run check on `tests/fixtures`, with the real engine host. Ignored by
//! default: it needs `GMAT_HOST` and `GMAT_ENGINE`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use app_core::actions::{ActionSession, CallOutcome};
use app_core::audit::{AuditLog, RotationConfig};
use serde_json::json;

/// File that a Python call in `check-python.script` would create if it ran.
const PYTHON_MARKER: &str = "python-ran.marker";

/// The real check on the fixtures. Ask mode is used, so no run starts; each
/// fixture is `edit` when no finding is listed. The Python and external force
/// cases are the ones that need the built plugins.
#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE and runs the engine check under sandbox-exec"]
fn live_check_gives_the_expected_class_for_each_fixture() {
    let host = PathBuf::from(env::var("GMAT_HOST").expect("GMAT_HOST must be set"));
    let engine = PathBuf::from(env::var("GMAT_ENGINE").expect("GMAT_ENGINE must be set"));
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let root = env::temp_dir().join(format!("gmat-live-check-{}", std::process::id()));
    fs::create_dir_all(&root).expect("audit folder");
    let audit = Arc::new(
        AuditLog::open(root.join("audit.jsonl"), RotationConfig::default()).expect("audit"),
    );
    let session = ActionSession::new(&fixtures, audit)
        .expect("session")
        .with_engine_paths(host, engine);
    let agent = session.agent_handle();
    let expected = [
        ("simple.script", true),
        ("check-python.script", false),
        ("check-external-force.script", false),
        // Its include is in the workspace and hashed by the inspection.
        ("check-include.script", true),
        ("target-converges.script", true),
        ("plot-xy.script", true),
        ("check-spk-outside.script", false),
        ("check-eop-outside.script", false),
    ];
    for (mission, is_edit) in expected {
        let outcome = agent
            .call("run.start", json!({ "path": mission }))
            .expect(mission);
        let CallOutcome::Pending { request } = outcome else {
            panic!("{mission}: expected a pending request, got {outcome:?}");
        };
        let shown = session
            .pending_requests()
            .expect("pending")
            .into_iter()
            .find(|p| p.id == request.id)
            .expect("pending request is listed");
        assert_eq!(
            shown.findings.is_empty(),
            is_edit,
            "{mission}: {:?}",
            shown.findings
        );
        session.reject(&request.id).expect("reject");
    }
    // The pre-run check must never run the Python call. A run would write this file.
    assert!(
        !fixtures.join(PYTHON_MARKER).exists(),
        "the pre-run check ran Python code: {PYTHON_MARKER} exists in the fixtures folder"
    );
    let _ = fs::remove_dir_all(&root);
}
