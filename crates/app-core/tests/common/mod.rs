//! Shared check reports for the pre-run check tests.
//!
//! Each test binary uses only some of these helpers, so unused ones are allowed.
#![allow(dead_code)]

use std::time::Duration;

use engine_client::{CheckError, LaunchConfig};
use engine_protocol::{
    CheckCall, CheckFile, CheckOutput, CheckResultFrame, CheckTruncated, CheckUnknown,
};

/// A report with nothing in it.
pub fn clean() -> CheckResultFrame {
    CheckResultFrame {
        python_calls: Vec::new(),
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

/// A clean report, edited by `edit`.
pub fn with(edit: impl FnOnce(&mut CheckResultFrame)) -> Result<CheckResultFrame, CheckError> {
    let mut frame = clean();
    edit(&mut frame);
    Ok(frame)
}

pub fn call(kind: &str, name: &str) -> CheckCall {
    CheckCall {
        kind: kind.to_string(),
        name: name.to_string(),
        location: "m.script:2".to_string(),
    }
}

pub fn output(path: &str) -> CheckOutput {
    CheckOutput {
        field: "ReportFile.Filename".to_string(),
        path: path.to_string(),
        location: "m.script:4".to_string(),
        inside_engine: false,
    }
}

pub fn file(kind: &str, path: &str) -> CheckFile {
    CheckFile {
        kind: kind.to_string(),
        path: path.to_string(),
        location: "m.script:5".to_string(),
        inside_engine: false,
    }
}

pub fn unknown(reason: &str) -> CheckUnknown {
    CheckUnknown {
        reason: reason.to_string(),
        location: "m.script:9".to_string(),
    }
}

/// A report builder, as a plain function so a case table can hold it.
pub type Build = fn(&LaunchConfig) -> Result<CheckResultFrame, CheckError>;

/// One case per line of the external rule: the report, and the finding kind it gives.
pub fn external_cases() -> Vec<(&'static str, &'static str, Build)> {
    vec![
        ("python call", "python", |_| {
            with(|r| r.python_calls.push(call("python", "os.system")))
        }),
        ("matlab call", "matlab", |_| {
            with(|r| r.matlab_calls.push(call("matlab", "system")))
        }),
        ("risk entry", "process", |_| {
            with(|r| r.risks.push(call("process", "curl")))
        }),
        ("unknown entry", "unknown", |_| {
            with(|r| r.unknown.push(unknown("cannot read")))
        }),
        ("output outside", "output", |_| {
            with(|r| r.outputs.push(output("/etc/gmat-out.txt")))
        }),
        ("output relative", "output", |_| {
            with(|r| r.outputs.push(output("out.txt")))
        }),
        ("output with dots", "output", |_| {
            with(|r| r.outputs.push(output("/tmp/x/../../etc/out")))
        }),
        ("input not listed", "input", |_| {
            with(|r| r.files.push(file("input", "/Users/nobody/data.txt")))
        }),
        ("check failed", "check-failed", |_| {
            Err(CheckError::TimedOut {
                limit: Duration::from_secs(30),
            })
        }),
        ("truncated python", "truncated", |_| {
            with(|r| r.truncated.python_calls = true)
        }),
        ("truncated matlab", "truncated", |_| {
            with(|r| r.truncated.matlab_calls = true)
        }),
        ("truncated outputs", "truncated", |_| {
            with(|r| r.truncated.outputs = true)
        }),
        ("truncated files", "truncated", |_| {
            with(|r| r.truncated.files = true)
        }),
        ("truncated risks", "truncated", |_| {
            with(|r| r.truncated.risks = true)
        }),
        ("truncated unknown", "truncated", |_| {
            with(|r| r.truncated.unknown = true)
        }),
    ]
}
