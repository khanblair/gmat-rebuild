//! Reads the engine install's files to tell whether a mission's Python calls can run: the startup
//! file enables a PythonInterface plugin, its dylib is installed, and the Python 3.9 to 3.14
//! library it links to is on disk. Files only: this never runs Python or any other program.

use std::fs;
use std::path::{Path, PathBuf};

/// Startup file, relative to the engine install folder. `scripts/build-engine` writes it.
const STARTUP_FILE: &str = "bin/gmat_startup_file.txt";
/// The stem of every PythonInterface plugin file, for example `libPythonInterface_py314`.
const PLUGIN_PREFIX: &str = "libPythonInterface_py";

/// Says whether Python 3.<minor> is installed. The default looks where `scripts/build-engine`
/// looks; tests pass their own answer.
pub(crate) type LibraryPresent = fn(u32) -> bool;

/// The engine install a check compares a mission with.
pub(crate) struct EngineFiles {
    pub(crate) dir: PathBuf,
    pub(crate) python_library: LibraryPresent,
    /// Plugins the user turned off. The host leaves them out of its startup file.
    pub(crate) plugins_off: Vec<String>,
}

impl EngineFiles {
    /// The install at `dir`, with the default Python search.
    pub(crate) fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            python_library: default_python_library,
            plugins_off: engine_client::plugins_off(),
        }
    }

    /// True when a PythonInterface plugin is enabled, installed, and its Python is present.
    pub(crate) fn python_ready(&self) -> bool {
        let Some(stem) = enabled_python_plugin(&self.dir, &self.plugins_off) else {
            return false;
        };
        let Some(minor) = python_minor(&stem) else {
            return false;
        };
        self.dir
            .join("plugins")
            .join(format!("{stem}.dylib"))
            .is_file()
            && (self.python_library)(minor)
    }
}

/// The file stem of the first enabled PLUGIN line that names a PythonInterface plugin and that
/// the user has not turned off.
fn enabled_python_plugin(dir: &Path, off: &[String]) -> Option<String> {
    let text = fs::read_to_string(dir.join(STARTUP_FILE)).ok()?;
    text.lines().find_map(|line| {
        let line = line.trim();
        if line.starts_with('#') {
            return None;
        }
        let (key, value) = line.split_once('=')?;
        if key.trim() != "PLUGIN" {
            return None;
        }
        let file = value.trim().rsplit('/').next()?;
        // The host matches a turned-off name against this part of the line.
        if off.iter().any(|name| name == file) {
            return None;
        }
        let stem = file.strip_suffix(".dylib").unwrap_or(file);
        stem.starts_with(PLUGIN_PREFIX).then(|| stem.to_owned())
    })
}

/// The minor version (9 to 14) in a plugin stem such as `libPythonInterface_py314`.
fn python_minor(stem: &str) -> Option<u32> {
    let digits = stem.strip_prefix(PLUGIN_PREFIX)?.strip_prefix('3')?;
    digits
        .parse::<u32>()
        .ok()
        .filter(|minor| (9..=14).contains(minor))
}

/// The default Python search: the Homebrew and python.org framework folders that
/// `scripts/build-engine` reads, checked for the library the plugin links to.
fn default_python_library(minor: u32) -> bool {
    [
        format!(
            "/opt/homebrew/opt/python@3.{minor}/Frameworks/Python.framework/Versions/3.{minor}"
        ),
        format!("/Library/Frameworks/Python.framework/Versions/3.{minor}"),
    ]
    .iter()
    .any(|root| {
        Path::new(root)
            .join("lib")
            .join(format!("libpython3.{minor}.dylib"))
            .is_file()
    })
}

#[cfg(test)]
#[path = "python_setup_tests.rs"]
mod python_setup_tests;
