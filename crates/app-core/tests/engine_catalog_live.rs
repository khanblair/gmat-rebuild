//! Live engine catalog check with the real engine host. Ignored by default: it
//! needs `GMAT_HOST` and `GMAT_ENGINE`.

use std::env;
use std::fs;
use std::path::PathBuf;

use std::sync::Arc;

use app_core::actions::ActionSession;
use app_core::audit::{AuditLog, RotationConfig};
use app_core::engine_catalog::EngineCatalog;
use engine_client::LaunchConfig;

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE and runs a real host under sandbox-exec"]
fn live_catalog_lists_spacecraft_and_propagate() {
    let host = PathBuf::from(env::var("GMAT_HOST").expect("GMAT_HOST must be set"));
    let engine = PathBuf::from(env::var("GMAT_ENGINE").expect("GMAT_ENGINE must be set"));
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let mission = fixtures.join("simple.script");
    let run_dir = env::temp_dir().join(format!("gmat-live-catalog-{}", std::process::id()));
    fs::create_dir_all(&run_dir).expect("run folder");

    let config = LaunchConfig::new(host, engine, mission, run_dir.clone(), true);
    let catalog = EngineCatalog::engine(Some(config));
    let first = catalog.catalog().expect("describe the engine");
    let again = catalog.catalog().expect("kept answer");

    assert!(
        first.resource_type("Spacecraft").is_some(),
        "Spacecraft is creatable"
    );
    assert!(first.fields("Spacecraft").is_some_and(|f| !f.is_empty()));
    assert!(first.has_command("Propagate"));
    let pressure = first
        .fields("ChemicalTank")
        .and_then(|fields| fields.iter().find(|field| field.name == "Pressure"));
    assert_eq!(
        pressure.and_then(|field| field.unit.as_deref()),
        Some("kPa"),
        "the engine reports the tank pressure unit"
    );
    assert!(Arc::ptr_eq(&first, &again));
    let _ = fs::remove_dir_all(&run_dir);
}

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE and runs a real host under sandbox-exec"]
fn live_session_catalog_comes_from_a_sandboxed_host_and_empties_its_folder() {
    let host = PathBuf::from(env::var("GMAT_HOST").expect("GMAT_HOST must be set"));
    let engine = PathBuf::from(env::var("GMAT_ENGINE").expect("GMAT_ENGINE must be set"));
    let base = env::temp_dir().join(format!("gmat-live-session-catalog-{}", std::process::id()));
    let workspace = base.join("workspace");
    fs::create_dir_all(&workspace).expect("workspace");
    let mission = workspace.join("simple.script");
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    fs::copy(fixture.join("simple.script"), &mission).expect("mission");

    let audit = AuditLog::open(base.join("audit.jsonl"), RotationConfig::default());
    let session = ActionSession::new(&workspace, Arc::new(audit.expect("audit")))
        .expect("session")
        .with_engine_paths(host, engine);
    let first = session
        .engine_catalog(&mission)
        .expect("describe the engine");
    let again = session.engine_catalog(&mission).expect("kept answer");

    assert!(first.fields("Spacecraft").is_some_and(|f| !f.is_empty()));
    assert!(Arc::ptr_eq(&first, &again));
    let describe = session.workspace().join(".gmat-rebuild/describe");
    let left = fs::read_dir(&describe).expect("describe folder").count();
    assert_eq!(left, 0, "the host's files are removed");
    drop(session);
    let _ = fs::remove_dir_all(&base);
}
