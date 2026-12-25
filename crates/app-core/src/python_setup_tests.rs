use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use engine_protocol::{CheckCall, CheckResultFrame, CheckTruncated};

use super::{EngineFiles, python_minor};
use crate::permissions::RiskClass;
use crate::python_hint::PYTHON_HINT;
use crate::run_check::{CheckScope, RunFinding, classify_checked};

const PLUGIN_LINE: &str = "PLUGIN = ../plugins/libPythonInterface_py314\n";
const PLUGIN_STEM: &str = "libPythonInterface_py314";

/// A fake engine install folder, removed when dropped.
struct Engine {
    dir: PathBuf,
}

impl Engine {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "gmat-python-setup-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(dir.join("bin")).expect("bin folder");
        fs::create_dir_all(dir.join("plugins")).expect("plugins folder");
        Self { dir }
    }

    fn startup(&self, text: &str) {
        fs::write(self.dir.join("bin").join("gmat_startup_file.txt"), text).expect("startup");
    }

    fn plugin(&self) {
        let path = self
            .dir
            .join("plugins")
            .join(format!("{PLUGIN_STEM}.dylib"));
        fs::write(path, b"").expect("plugin");
    }

    fn files(&self, python_library: fn(u32) -> bool) -> EngineFiles {
        EngineFiles {
            dir: self.dir.clone(),
            python_library,
            plugins_off: Vec::new(),
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn python_frame(calls: usize) -> CheckResultFrame {
    CheckResultFrame {
        python_calls: (0..calls)
            .map(|n| CheckCall {
                kind: "python".to_owned(),
                name: format!("Python.m{n}.run"),
                location: format!("mission.script:{}", n + 1),
            })
            .collect(),
        matlab_calls: Vec::new(),
        outputs: Vec::new(),
        files: Vec::new(),
        risks: Vec::new(),
        unknown: Vec::new(),
        truncated: CheckTruncated {
            python_calls: false,
            matlab_calls: false,
            outputs: false,
            files: false,
            risks: false,
            unknown: false,
        },
    }
}

fn kinds(findings: &[RunFinding]) -> Vec<&str> {
    findings.iter().map(|f| f.kind.as_str()).collect()
}

#[test]
fn python_call_with_plugin_present_gives_no_setup_finding() {
    let engine = Engine::new("present");
    engine.startup(PLUGIN_LINE);
    engine.plugin();
    let files = engine.files(|_| true);
    let (risk, findings) =
        classify_checked(Ok(python_frame(1)), &CheckScope::empty(), Some(&files));
    assert_eq!(risk, RiskClass::External);
    assert_eq!(kinds(&findings), vec!["python"]);
}

fn commented_plugin_line(engine: &Engine) {
    engine.startup("# PLUGIN = ../plugins/libPythonInterface_py314\n");
    engine.plugin();
}

fn no_startup_file(engine: &Engine) {
    engine.plugin();
}

fn no_dylib(engine: &Engine) {
    engine.startup(PLUGIN_LINE);
}

fn no_python_library(engine: &Engine) {
    engine.startup(PLUGIN_LINE);
    engine.plugin();
}

/// One broken setup: its label, how the engine folder is broken, and the library check.
type Case = (&'static str, fn(&Engine), fn(u32) -> bool);

#[test]
fn python_call_with_plugin_absent_gives_the_setup_sentence_first() {
    let cases: [Case; 4] = [
        ("no-line", commented_plugin_line, |_| true),
        ("no-startup", no_startup_file, |_| true),
        ("no-dylib", no_dylib, |_| true),
        ("no-python", no_python_library, |_| false),
    ];
    for (label, setup, library) in cases {
        let engine = Engine::new(label);
        setup(&engine);
        let files = engine.files(library);
        let (risk, findings) =
            classify_checked(Ok(python_frame(1)), &CheckScope::empty(), Some(&files));
        assert_eq!(risk, RiskClass::External, "{label}");
        assert_eq!(kinds(&findings), vec!["python-setup", "python"], "{label}");
        assert_eq!(findings[0].name, PYTHON_HINT, "{label}");
    }
}

#[test]
fn a_turned_off_python_plugin_gives_the_setup_sentence() {
    let engine = Engine::new("turned-off");
    engine.startup(PLUGIN_LINE);
    engine.plugin();
    let mut files = engine.files(|_| true);
    // The name is the last part of the path on the PLUGIN line, as the host compares it.
    let line = PLUGIN_LINE.trim();
    let name = line.rsplit('/').next().expect("plugin name");
    files.plugins_off = vec![name.to_owned()];
    let (_, findings) = classify_checked(Ok(python_frame(1)), &CheckScope::empty(), Some(&files));
    assert_eq!(kinds(&findings), vec!["python-setup", "python"]);
}

#[test]
fn mission_without_python_call_gives_no_setup_finding() {
    let engine = Engine::new("no-call");
    let files = engine.files(|_| false);
    let (risk, findings) =
        classify_checked(Ok(python_frame(0)), &CheckScope::empty(), Some(&files));
    assert_eq!(risk, RiskClass::Edit);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn truncated_python_list_counts_as_a_python_call() {
    let engine = Engine::new("truncated");
    let files = engine.files(|_| false);
    let mut frame = python_frame(0);
    frame.truncated.python_calls = true;
    let (_, findings) = classify_checked(Ok(frame), &CheckScope::empty(), Some(&files));
    assert_eq!(kinds(&findings), vec!["python-setup", "truncated"]);
}

#[test]
fn no_engine_given_skips_the_setup_check() {
    let (_, findings) = classify_checked(Ok(python_frame(1)), &CheckScope::empty(), None);
    assert_eq!(kinds(&findings), vec!["python"]);
}

#[test]
fn only_python_versions_three_nine_to_three_fourteen_are_read() {
    assert_eq!(python_minor("libPythonInterface_py39"), Some(9));
    assert_eq!(python_minor("libPythonInterface_py314"), Some(14));
    assert_eq!(python_minor("libPythonInterface_py38"), None);
    assert_eq!(python_minor("libPythonInterface_py315"), None);
    assert_eq!(python_minor("libPythonInterface_py"), None);
}
