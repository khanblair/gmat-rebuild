//! Finds the user's own GMAT R2026a install. The app ships no GMAT data, samples or help.
//!
//! Order: the `GMAT_DATA` environment value, then the saved choice, then the folders
//! `/Applications` and `~/Applications`. An install is a folder with `data/planetary_ephem`
//! and `data/gravity`. Its name must not name another GMAT version.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use crate::run_config::default_settings_path;

/// The GMAT version the app supports. A folder name that names another version is refused.
pub const SUPPORTED_VERSION: &str = "R2026a";
/// Environment value that names the install folder and skips the search.
pub const ENV_OVERRIDE: &str = "GMAT_DATA";
/// Name of the file, in the app's settings folder, that holds the saved install folder.
pub const SAVED_CHOICE_FILE: &str = "gmat-install.txt";

/// Result of looking for the GMAT install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GmatInstall {
    /// A valid R2026a install folder.
    Found(PathBuf),
    /// No install was found. The window says so and offers "Choose GMAT folder".
    Missing,
    /// A GMAT folder of another version. `name` is the folder name.
    WrongVersion { name: String },
    /// A folder that was named or chosen but is not an R2026a install.
    Invalid { path: PathBuf, reason: String },
}

impl GmatInstall {
    /// The message to show when there is no usable install. None when one was found.
    pub fn message(&self) -> Option<String> {
        match self {
            Self::Found(_) => None,
            Self::Missing => Some(format!(
                "GMAT {SUPPORTED_VERSION} was not found. Install it, or choose its folder."
            )),
            Self::WrongVersion { name } => Some(format!(
                "\"{name}\" is another GMAT version. The app needs GMAT {SUPPORTED_VERSION}."
            )),
            Self::Invalid { reason, .. } => Some(reason.clone()),
        }
    }
}

/// Samples folder of an install, in the stock Mac layout.
pub fn samples_dir(install: &Path) -> PathBuf {
    install.join("samples")
}

/// Help pages folder of an install (`docs/help/html`).
pub fn help_dir(install: &Path) -> PathBuf {
    install.join("docs").join("help").join("html")
}

/// GMAT data folder of an install (`data`). The engine host reads it; the sandbox never writes it.
pub fn data_dir(install: &Path) -> PathBuf {
    install.join("data")
}

/// Texture folder of an install (`data/graphics/texture`).
pub fn texture_dir(install: &Path) -> PathBuf {
    data_dir(install).join("graphics").join("texture")
}

/// Checks one folder. A valid install is returned as `Found`.
pub fn check_install(path: &Path) -> GmatInstall {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Some(version) = version_in_name(&name)
        && version != SUPPORTED_VERSION
    {
        return GmatInstall::WrongVersion { name };
    }
    let data = data_dir(path);
    if data.join("planetary_ephem").is_dir() && data.join("gravity").is_dir() {
        GmatInstall::Found(path.to_path_buf())
    } else {
        GmatInstall::Invalid {
            path: path.to_path_buf(),
            reason: format!(
                "{} is not a GMAT folder: data/planetary_ephem and data/gravity are missing.",
                path.display()
            ),
        }
    }
}

/// The version token in a folder name, such as `R2026a`: `R`, four digits, one lowercase letter.
pub fn version_in_name(name: &str) -> Option<String> {
    let bytes = name.as_bytes();
    (0..bytes.len().saturating_sub(5)).find_map(|start| {
        let digits = &bytes[start + 1..start + 5];
        let is_version = bytes[start] == b'R'
            && digits.iter().all(u8::is_ascii_digit)
            && bytes[start + 5].is_ascii_lowercase();
        is_version.then(|| name[start..start + 6].to_owned())
    })
}

/// Looks for the install. `env` is the `GMAT_DATA` value, `saved` the saved choice, and
/// `folders` the folders to search. A given `env` or `saved` value is final: when it is not a
/// valid install, that result is returned and the search is skipped.
pub fn locate(env: Option<&OsStr>, saved: Option<&Path>, folders: &[PathBuf]) -> GmatInstall {
    if let Some(value) = env.filter(|value| !value.is_empty()) {
        return check_install(Path::new(value));
    }
    if let Some(path) = saved {
        return check_install(path);
    }
    search(folders)
}

/// Looks in each folder for a GMAT install. The first valid one wins. A folder of another
/// version is reported only when no valid install is found.
fn search(folders: &[PathBuf]) -> GmatInstall {
    let mut other_version = None;
    for folder in folders {
        let Ok(entries) = fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.to_ascii_uppercase().starts_with("GMAT") || !entry.path().is_dir() {
                continue;
            }
            match check_install(&entry.path()) {
                GmatInstall::Found(path) => return GmatInstall::Found(path),
                wrong @ GmatInstall::WrongVersion { .. } => other_version = Some(wrong),
                GmatInstall::Missing | GmatInstall::Invalid { .. } => {}
            }
        }
    }
    other_version.unwrap_or(GmatInstall::Missing)
}

/// The folders searched for an install: `/Applications` and `~/Applications` when a home
/// folder is known.
pub fn search_folders(home: Option<&OsStr>) -> Vec<PathBuf> {
    let mut folders = vec![PathBuf::from("/Applications")];
    if let Some(home) = home.filter(|value| !value.is_empty()) {
        folders.push(Path::new(home).join("Applications"));
    }
    folders
}

/// Where the saved choice is kept: `gmat-install.txt` in the app's settings folder.
pub fn saved_choice_path() -> Result<PathBuf, String> {
    let settings = default_settings_path()?;
    let folder = settings
        .parent()
        .ok_or_else(|| "The settings folder is not known.".to_owned())?;
    Ok(folder.join(SAVED_CHOICE_FILE))
}

/// Reads the saved install folder. None when nothing is saved.
pub fn read_saved_choice(file: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(file).ok()?;
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

/// Saves the chosen install folder to `file`, creating its folder when needed.
pub fn save_choice(file: &Path, install: &Path) -> Result<(), String> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)
            .map_err(|err| format!("Could not create {}: {err}.", folder.display()))?;
    }
    fs::write(file, format!("{}\n", install.display()))
        .map_err(|err| format!("Could not save the GMAT folder: {err}."))
}

/// Full lookup for the app: reads `GMAT_DATA`, the saved choice and the search folders.
/// Run it on the background executor.
pub fn locate_installed() -> GmatInstall {
    let env = std::env::var_os(ENV_OVERRIDE);
    let saved = saved_choice_path()
        .ok()
        .and_then(|file| read_saved_choice(&file));
    let home = std::env::var_os("HOME");
    locate(
        env.as_deref(),
        saved.as_deref(),
        &search_folders(home.as_deref()),
    )
}

#[cfg(test)]
#[path = "gmat_install_tests.rs"]
mod tests;
