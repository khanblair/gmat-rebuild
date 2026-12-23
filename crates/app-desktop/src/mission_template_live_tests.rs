//! Ignored tests that prove every add-menu template loads in the real GMAT engine.
//!
//! Each template is written into a small mission with the resources the fixture creates, then the
//! engine's pre-run load check runs on it. Run manually with `GMAT_HOST` and `GMAT_ENGINE` set:
//! `cargo test -p app-desktop mission_template_live_tests -- --ignored`

use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use engine_client::{LaunchConfig, pre_run_check};

use crate::command_templates::{ADDABLE_TYPES, command_template};
use crate::resource_ops::ResourceRecord;

/// Longest time one load check may take, host start-up included.
const LOAD_TIME_LIMIT: Duration = Duration::from_secs(60);

static LIVE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// The resources every template fixture creates, as (type, name) pairs.
const FIXTURE_RESOURCES: &[(&str, &str)] = &[
    ("Spacecraft", "Sat"),
    ("Propagator", "Prop"),
    ("ImpulsiveBurn", "Burn"),
    ("FiniteBurn", "FB"),
    ("ThrustHistoryFile", "TH"),
    ("ReportFile", "RF"),
    ("OrbitView", "View"),
    ("XYPlot", "XY"),
    ("Variable", "var"),
    ("DifferentialCorrector", "DC1"),
    ("Yukon", "Opt"),
];

fn fixture_resources() -> Vec<ResourceRecord> {
    FIXTURE_RESOURCES
        .iter()
        .map(|(type_name, name)| ResourceRecord {
            name: (*name).to_string(),
            type_name: (*type_name).to_string(),
            include: None,
        })
        .collect()
}

/// The creation lines for the fixture resources, plus the propagator's force model.
fn creation_lines() -> String {
    let mut text = String::new();
    for (type_name, name) in FIXTURE_RESOURCES {
        text.push_str(&format!("Create {type_name} {name};\n"));
    }
    text.push_str("Create ForceModel FM;\nProp.FM = FM;\n");
    text
}

/// A fresh folder with a mission script holding `body`, and the config to load it.
fn mission_config(body: &str) -> (PathBuf, LaunchConfig) {
    let host = env::var_os("GMAT_HOST").expect("GMAT_HOST must be set for ignored tests");
    let engine = env::var_os("GMAT_ENGINE").expect("GMAT_ENGINE must be set for ignored tests");
    let id = LIVE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let root = env::temp_dir().join(format!(
        "gmat-desktop-templates-{}-{id}",
        std::process::id()
    ));
    fs::create_dir_all(&root).expect("create temp folder");
    let script = root.join("mission.script");
    fs::write(&script, body).expect("write mission script");
    let config = LaunchConfig::new(
        PathBuf::from(host),
        PathBuf::from(engine),
        script,
        root.clone(),
        true,
    );
    (root, config)
}

/// Loads one mission with the engine's pre-run check. Returns the engine's message on failure.
fn load_message(template_type: &str, body: &str) -> Result<(), String> {
    let (root, config) = mission_config(body);
    let result = pre_run_check(&config, LOAD_TIME_LIMIT);
    let _ = fs::remove_dir_all(&root);
    result
        .map(|_| ())
        .map_err(|err| format!("{template_type}: {err}"))
}

fn mission_with_command(text: &str) -> String {
    format!("{}BeginMissionSequence;\n{text}\n", creation_lines())
}

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE"]
fn mission_template_live_every_template_loads_in_the_engine() {
    let resources = fixture_resources();
    let mut failures = Vec::new();
    for template_type in ADDABLE_TYPES {
        let text = command_template(template_type, &resources)
            .unwrap_or_else(|| panic!("no template for {template_type}"));
        if let Err(message) = load_message(template_type, &mission_with_command(&text)) {
            failures.push(format!("{message}\n  template: {text}"));
        }
    }
    assert!(
        failures.is_empty(),
        "templates that did not load:\n{}",
        failures.join("\n")
    );
}

/// Proves the load check refuses a command the engine cannot read, so a passing run means the
/// templates were really loaded.
#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE"]
fn mission_template_live_bad_command_is_refused() {
    let body = mission_with_command("NotAGmatCommand Sat;");
    assert!(load_message("bad", &body).is_err());
}
