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

use crate::command_templates::{ADDABLE_TYPES, command_template, command_template_at};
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

/// Resources that only some templates need. Each is created only in the mission of a template that
/// uses it (see `extra_lines`), so one bad fixture cannot break the other templates.
const EXTRA_RESOURCES: &[(&str, &str)] = &[
    ("OpenFramesInterface", "OFI"),
    ("DynamicDataDisplay", "DDD"),
    ("EclipseLocator", "EL"),
    ("Simulator", "Sim"),
    ("BatchEstimator", "BE"),
    ("Smoother", "Smo"),
    ("FileInterface", "tvhf"),
];

/// The lines that create the extra resources one template needs. Empty for the other templates.
fn extra_lines(template_type: &str) -> &'static str {
    match template_type {
        "PenUp" | "PenDown" => "Create OpenFramesInterface OFI;\n",
        "UpdateDynamicData" => "Create DynamicDataDisplay DDD;\n",
        "FindEvents" => "Create EclipseLocator EL;\nEL.Spacecraft = Sat;\n",
        "RunSimulator" => "Create Simulator Sim;\n",
        "RunEstimator" => "Create BatchEstimator BE;\n",
        "RunSmoother" => "Create Smoother Smo;\n",
        "Set" => "Create FileInterface tvhf;\n",
        _ => "",
    }
}

fn fixture_resources() -> Vec<ResourceRecord> {
    FIXTURE_RESOURCES
        .iter()
        .chain(EXTRA_RESOURCES)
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

/// The mission for one command: the shared fixture, the extra resources that command needs, then
/// the command in the mission sequence.
fn mission_with_command(template_type: &str, text: &str) -> String {
    format!(
        "{}{}BeginMissionSequence;\n{text}\n",
        creation_lines(),
        extra_lines(template_type)
    )
}

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE"]
fn mission_template_live_every_template_loads_in_the_engine() {
    let resources = fixture_resources();
    let mut failures = Vec::new();
    for template_type in ADDABLE_TYPES {
        let text = command_template(template_type, &resources)
            .unwrap_or_else(|| panic!("no template for {template_type}"));
        let body = mission_with_command(template_type, &text);
        if let Err(message) = load_message(template_type, &body) {
            failures.push(format!("{message}\n  template: {text}"));
        }
    }
    assert!(
        failures.is_empty(),
        "templates that did not load:\n{}",
        failures.join("\n")
    );
}

/// Each place a plot or locator command can take its resource, with the lines that create only that
/// resource. The first plot or locator kind in the template order is the one offered.
const RESOURCE_VARIANTS: &[(&str, &str, &str)] = &[
    ("PenUp", "XYPlot", "Create XYPlot P1;\n"),
    ("PenUp", "OrbitView", "Create OrbitView P1;\n"),
    ("PenUp", "GroundTrackPlot", "Create GroundTrackPlot P1;\n"),
    (
        "PenUp",
        "OpenFramesInterface",
        "Create OpenFramesInterface P1;\n",
    ),
    ("PenDown", "XYPlot", "Create XYPlot P1;\n"),
    ("PenDown", "OrbitView", "Create OrbitView P1;\n"),
    ("PenDown", "GroundTrackPlot", "Create GroundTrackPlot P1;\n"),
    (
        "PenDown",
        "OpenFramesInterface",
        "Create OpenFramesInterface P1;\n",
    ),
    (
        "FindEvents",
        "EclipseLocator",
        "Create Spacecraft Sat;\nCreate EclipseLocator P1;\nP1.Spacecraft = Sat;\n",
    ),
    (
        "FindEvents",
        "ContactLocator",
        "Create Spacecraft Sat;\nCreate ContactLocator P1;\nP1.Target = Sat;\n",
    ),
];

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE"]
fn mission_template_live_every_resource_variant_loads_in_the_engine() {
    let mut failures = Vec::new();
    for (command, resource_type, lines) in RESOURCE_VARIANTS {
        let resources = [ResourceRecord {
            name: "P1".to_string(),
            type_name: (*resource_type).to_string(),
            include: None,
        }];
        let text = command_template(command, &resources)
            .unwrap_or_else(|| panic!("no template for {command} on {resource_type}"));
        let body = format!("{lines}BeginMissionSequence;\n{text}\n");
        if let Err(message) = load_message(command, &body) {
            failures.push(format!("{message}\n  template: {text}"));
        }
    }
    assert!(
        failures.is_empty(),
        "resource variants that did not load:\n{}",
        failures.join("\n")
    );
}

/// The solver blocks and the commands each one takes inside it. The block is closed after the
/// command, with a propagate so the block holds a run.
const SOLVER_CASES: &[(&str, &str, &str)] = &[
    ("Vary", "Target", "DC1"),
    ("Achieve", "Target", "DC1"),
    ("Vary", "Optimize", "Opt"),
    ("Minimize", "Optimize", "Opt"),
    ("NonlinearConstraint", "Optimize", "Opt"),
];

/// The block header and its end line for a solver block of this kind.
fn solver_block_lines(kind: &str, solver: &str, command: &str) -> String {
    let (header, end) = match kind {
        "Target" => ("Target", "EndTarget"),
        _ => ("Optimize", "EndOptimize"),
    };
    format!(
        "{header} {solver} {{SolveMode = Solve, ExitMode = DiscardAndContinue, ShowProgressWindow = false}};\n\
         {command}\n\
         Propagate Prop(Sat) {{Sat.ElapsedSecs = 60}};\n\
         {end};\n"
    )
}

#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE"]
fn mission_template_live_solver_commands_load_inside_their_block() {
    let resources = fixture_resources();
    let mut failures = Vec::new();
    for (command, kind, solver) in SOLVER_CASES {
        let text = command_template_at(command, &resources, Some((*kind, *solver)))
            .unwrap_or_else(|| panic!("no template for {command} in {kind}"));
        let body = format!(
            "{}BeginMissionSequence;\n{}",
            creation_lines(),
            solver_block_lines(kind, solver, &text)
        );
        if let Err(message) = load_message(command, &body) {
            failures.push(format!("{message}\n  template: {text}"));
        }
    }
    assert!(
        failures.is_empty(),
        "solver commands that did not load:\n{}",
        failures.join("\n")
    );
}

/// Proves the load check refuses a command the engine cannot read, so a passing run means the
/// templates were really loaded.
#[test]
#[ignore = "requires GMAT_HOST and GMAT_ENGINE"]
fn mission_template_live_bad_command_is_refused() {
    let body = mission_with_command("bad", "NotAGmatCommand Sat;");
    assert!(load_message("bad", &body).is_err());
}
