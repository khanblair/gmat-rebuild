//! Live check that the names completion offers are not unknown to the engine.
//!
//! The probe is built from exactly what `completion_names` offers: each type after `Create`,
//! and each field after `Name.` for a resource of that type. Every probe object sets each
//! offered field that has a usable default to the value the engine reports. Only load errors
//! that say a type or field is unknown fail the test. Other rejections, such as a value that
//! depends on another field or a reference to a missing object, are printed and do not fail it.
//!
//! Ignored by default: it needs `GMAT_HOST` and `GMAT_ENGINE` and runs a real host under
//! sandbox-exec.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use app_core::engine_catalog::{Catalog, EngineCatalog};
use engine_client::{CheckError, LaunchConfig, pre_run_check};

use crate::resource_catalog::CatalogState;
use crate::resource_ops::ResourceRecord;
use crate::script_completion::{completion_names, engine_type_name};

/// Longest time the probe load may take, host start-up included.
const LOAD_TIME_LIMIT: Duration = Duration::from_secs(120);

/// The probe mission, how many offered fields it set, and how many it could not set.
struct Probe {
    text: String,
    set: usize,
    left_out: usize,
}

/// The lowest number of fields the probe must set. Fewer means the probe is nearly empty and the
/// check would pass without testing the names.
const MIN_FIELDS_SET: usize = 100;

/// The type names completion offers after `Create`.
fn types_offered(state: &CatalogState) -> Vec<String> {
    completion_names(state, &[]).items_for("Create ")
}

/// The default the engine reports for a field. None when the field is read-only or has none.
fn default_for(catalog: &Catalog, engine_type: &str, field: &str) -> Option<String> {
    let spec = catalog
        .fields(engine_type)?
        .iter()
        .find(|f| f.name == field)?;
    if spec.read_only == Some(true) {
        return None;
    }
    spec.default
        .clone()
        .filter(|default| !default.trim().is_empty())
}

/// One probe object per offered type, then each field completion offers for it.
fn build_probe(state: &CatalogState, catalog: &Catalog) -> Probe {
    let records: Vec<ResourceRecord> = types_offered(state)
        .into_iter()
        .enumerate()
        .map(|(index, type_name)| ResourceRecord {
            name: format!("Probe{index}"),
            type_name,
            include: None,
        })
        .collect();
    let source = completion_names(state, &records);
    let mut probe = Probe {
        text: String::new(),
        set: 0,
        left_out: 0,
    };
    for record in &records {
        // An Array needs a size before it loads, so the probe gives it one.
        let header = if record.type_name == "Array" {
            format!("Create Array {}[1,1];\n", record.name)
        } else {
            format!("Create {} {};\n", record.type_name, record.name)
        };
        probe.text.push_str(&header);
        let engine_type = engine_type_name(&record.type_name);
        for field in source.items_for(&format!("{}.", record.name)) {
            match default_for(catalog, engine_type, &field) {
                Some(default) => {
                    probe.set += 1;
                    probe
                        .text
                        .push_str(&format!("{}.{field} = {default};\n", record.name));
                }
                None => probe.left_out += 1,
            }
        }
    }
    probe.text.push_str("BeginMissionSequence;\n");
    probe
}

/// True when a GMAT error line says the engine does not know the type or the field.
/// The field wording is the one GMAT printed for an unknown field in the probe log. The type
/// wording is not yet seen in a log, so it is matched loosely.
fn names_unknown(line: &str) -> bool {
    let field_unknown = line.contains("field name \"") && line.contains("is not permitted");
    let type_unknown = line.contains("object type")
        && ["nknown", "not a valid", "not recognized", "nrecognized"]
            .iter()
            .any(|word| line.contains(word));
    field_unknown || type_unknown
}

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE and runs a real host under sandbox-exec"]
fn live_completion_names_are_not_unknown_to_the_engine() {
    let host = PathBuf::from(env::var("GMAT_HOST").expect("GMAT_HOST must be set"));
    let engine = PathBuf::from(env::var("GMAT_ENGINE").expect("GMAT_ENGINE must be set"));
    let fixture =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/simple.script");
    let root = env::temp_dir().join(format!("gmat-live-completion-names-{}", std::process::id()));
    fs::create_dir_all(&root).expect("probe folder");

    let describe = LaunchConfig::new(host.clone(), engine.clone(), fixture, root.clone(), true);
    let catalog: Arc<Catalog> = EngineCatalog::engine(Some(describe))
        .catalog()
        .expect("describe the engine");
    let state = CatalogState::Ready(Arc::clone(&catalog));
    let probe = build_probe(&state, &catalog);
    let mission = root.join("probe.script");
    fs::write(&mission, &probe.text).expect("write the probe mission");
    let check = LaunchConfig::new(host, engine, mission, root.clone(), true);
    let result = pre_run_check(&check, LOAD_TIME_LIMIT);
    let _ = fs::remove_dir_all(&root);

    println!(
        "probed {} types; set {} fields; {} offered fields left out (read-only or no default)",
        types_offered(&state).len(),
        probe.set,
        probe.left_out
    );
    assert!(
        probe.set > MIN_FIELDS_SET,
        "the probe set only {} fields, so the check would not test the names",
        probe.set
    );
    match result {
        Ok(_) => {}
        Err(CheckError::LoadError { message, lines }) => {
            let (unknown, other): (Vec<&str>, Vec<&str>) = message
                .lines()
                .filter(|line| !line.trim().is_empty())
                .partition(|line| names_unknown(line));
            for line in &other {
                println!("rejected, not a name error: {line}");
            }
            println!("host reported lines {lines:?}");
            assert!(
                unknown.is_empty(),
                "the engine does not know these completion names:\n{}",
                unknown.join("\n")
            );
        }
        Err(other) => panic!("pre-run check failed: {other}"),
    }
}
