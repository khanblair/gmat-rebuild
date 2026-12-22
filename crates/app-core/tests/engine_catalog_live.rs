//! Live engine catalog check with the real engine host. Ignored by default: it
//! needs `GMAT_HOST` and `GMAT_ENGINE`.

use std::env;
use std::fs;
use std::path::PathBuf;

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
    assert!(std::sync::Arc::ptr_eq(&first, &again));
    let _ = fs::remove_dir_all(&run_dir);
}
