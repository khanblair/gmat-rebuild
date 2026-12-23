//! Script facts: functions, solver commands, hidden progress flags and includes.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use app_core::script_facts::ScriptFacts;

/// Gives each temp folder of this file its own name, even when two tests start in the same
/// clock step.
static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let id = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "app-core-facts-{tag}-{}-{nanos}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self(fs::canonicalize(&path).expect("canonical temp dir"))
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).expect("write fixture file");
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Facts of a main script written in `dir` as `main.script`.
fn facts_in(dir: &TempDir, script: &str) -> ScriptFacts {
    dir.write("main.script", script);
    let main = dir.0.join("main.script");
    ScriptFacts::analyze(&dir.0, &main, script.as_bytes())
}

fn facts_of(script: &str) -> ScriptFacts {
    let dir = TempDir::new("inline");
    facts_in(&dir, script)
}

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|err| panic!("read {}: {err}", path.display()))
}

#[test]
fn converging_target_fixture_has_one_solver_and_no_risk() {
    let dir = TempDir::new("fixture-converges");
    let facts = facts_in(&dir, &fixture("target-converges.script"));
    assert!(facts.has_solver_command());
    assert!(!facts.creates_function());
    assert!(!facts.solver_name_unknown());
    assert!(facts.solver_names().contains("DC"));
    assert!(!facts.may_hide_loop_failure());
}

#[test]
fn deleted_plot_fixture_creates_a_function() {
    let dir = TempDir::new("fixture-plot");
    let facts = facts_in(&dir, &fixture("deleted-plot.script"));
    assert!(facts.creates_function());
}

#[test]
fn repeated_target_fixture_is_not_a_loop_risk() {
    let facts = facts_of(&fixture("repeated-target-hidden.script"));
    assert!(facts.has_solver_command());
    assert!(
        !facts.may_hide_loop_failure(),
        "ShowProgress outside a loop is left to the host"
    );
}

#[test]
fn function_inside_an_include_is_seen() {
    let dir = TempDir::new("include-function");
    dir.write("body.script", "Create GmatFunction Helper;\n");
    let facts = facts_in(
        &dir,
        "Create Spacecraft Sat;\n#Include 'body.script'\nBeginMissionSequence;\n",
    );
    assert!(facts.creates_function());
}

#[test]
fn commented_out_function_and_target_are_ignored() {
    let script =
        "% Create GmatFunction Old;\n% Target DC;\nCreate Spacecraft Sat;\nBeginMissionSequence;\n";
    let facts = facts_of(script);
    assert!(!facts.creates_function());
    assert!(!facts.has_solver_command());
}

#[test]
fn bare_carriage_return_ends_a_comment() {
    let facts = facts_of("% note\rTarget DC1;\rEndTarget;\r");
    assert!(facts.has_solver_command());
    assert!(facts.solver_names().contains("DC1"));
}

#[test]
fn percent_inside_quotes_is_not_a_comment() {
    let facts = facts_of("Sat.Name = '50%';\nTarget DC;\nEndTarget;\n");
    assert!(facts.solver_names().contains("DC"));
}

#[test]
fn byte_order_mark_is_dropped() {
    let facts = facts_of("\u{feff}Target DC;\nEndTarget;\n");
    assert!(facts.solver_names().contains("DC"));
}

#[test]
fn quoted_label_before_solver_name() {
    let facts = facts_of("Target 'Fix' DC1 {MaximumIterations = 5};\nEndTarget;\n");
    assert!(facts.solver_names().contains("DC1"));
    assert!(!facts.solver_name_unknown());
}

#[test]
fn multi_name_function_creation_is_seen() {
    let facts = facts_of("Create GmatFunction A B;\n");
    assert!(facts.creates_function());
}

#[test]
fn include_outside_the_mission_folder_is_unreadable() {
    let parent = TempDir::new("outside-parent");
    parent.write("outside.script", "Create GmatFunction Far;\n");
    let mission = parent.0.join("mission");
    fs::create_dir_all(&mission).expect("create mission folder");
    let script = "#Include '../outside.script'\n";
    fs::write(mission.join("main.script"), script).expect("write main");
    let facts = ScriptFacts::analyze(&mission, &mission.join("main.script"), script.as_bytes());
    assert!(
        facts.creates_function(),
        "an include outside the folder must count as a risk"
    );
}

#[test]
fn missing_include_counts_as_a_function() {
    let facts = facts_of(&fixture("missing-include.script"));
    assert!(facts.creates_function());
}

#[test]
fn cyclic_include_counts_as_a_function() {
    let dir = TempDir::new("cycle");
    dir.write("loop.script", "#Include 'loop.script'\n");
    let facts = facts_in(&dir, "#Include 'loop.script'\n");
    assert!(facts.creates_function());
}

#[test]
fn include_nested_past_the_depth_limit_counts_as_a_function() {
    let dir = TempDir::new("deep");
    dir.write("l1.script", "#Include 'l2.script'\n");
    dir.write("l2.script", "#Include 'l3.script'\n");
    dir.write("l3.script", "#Include 'l4.script'\n");
    dir.write("l4.script", "#Include 'l5.script'\n");
    dir.write("l5.script", "Target DC;\nEndTarget;\n");
    let facts = facts_in(&dir, "#Include 'l1.script'\n");
    assert!(facts.creates_function());
}

#[test]
fn hidden_solver_in_a_looped_include_gives_risk() {
    let dir = TempDir::new("looped-include");
    dir.write("body.script", "Target DC;\nEndTarget;\n");
    let script = "Create DifferentialCorrector DC;\nDC.ShowProgress = false;\nWhile i < 2;\n#Include 'body.script'\nEndWhile;\n";
    let facts = facts_in(&dir, script);
    assert!(facts.may_hide_loop_failure());
}

#[test]
fn show_progress_with_gmat_prefix_is_read() {
    let script = "GMAT DC.ShowProgress = false;\nFor i = 1:2;\nTarget DC;\nEndTarget;\nEndFor;\n";
    let facts = facts_of(script);
    assert!(facts.may_hide_loop_failure());
}

#[test]
fn show_progress_true_is_not_a_risk() {
    let script = "DC.ShowProgress = true;\nFor i = 1:2;\nTarget DC;\nEndTarget;\nEndFor;\n";
    assert!(!facts_of(script).may_hide_loop_failure());
}

#[test]
fn solver_and_hidden_progress_in_while_without_semicolons_are_seen() {
    let facts = facts_of(
        "Create DifferentialCorrector DC\nDC.ShowProgress = false\nWhile i < 2\nTarget DC\nEndTarget\nEndWhile\n",
    );
    assert!(facts.has_solver_command());
    assert!(facts.solver_names().contains("DC"));
    assert!(facts.may_hide_loop_failure());
}

#[test]
fn continuation_joins_lines_but_next_newline_ends_statement() {
    let facts = facts_of("Create Spacecraft ...\n Sat\nCreate GmatFunction Helper\n");
    assert!(facts.creates_function());
}

#[test]
fn transpose_does_not_hide_function_or_hidden_solver_on_later_lines() {
    let facts = facts_of(
        "B = A'\nCreate GmatFunction Helper\nDC.ShowProgress = false\nWhile i < 2\nTarget DC\nEndTarget\nEndWhile\n",
    );
    assert!(facts.creates_function());
    assert!(facts.has_solver_command());
    assert!(facts.may_hide_loop_failure());
}

#[test]
fn target_inside_target_counts_as_a_loop() {
    let script = "DC.ShowProgress = false;\nTarget Outer;\nTarget DC;\nEndTarget;\nEndTarget;\n";
    assert!(facts_of(script).may_hide_loop_failure());
}

#[test]
fn unreadable_solver_name_in_loop_matches_any_hidden_solver() {
    let script = "DC.ShowProgress = false;\nWhile x;\nTarget 'open\nEndWhile;\n";
    assert!(facts_of(script).may_hide_loop_failure());
}

#[test]
fn file_with_only_a_comment_has_no_facts_of_note() {
    let facts = facts_of("% only a comment\n");
    assert!(!facts.creates_function());
    assert!(!facts.has_solver_command());
    assert!(!facts.may_hide_loop_failure());
}
