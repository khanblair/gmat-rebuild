//! Wiring of the user's GMAT install into the app: where the lookup looks, the install a run
//! uses, the check that Run needs GMAT data, and the folders for samples and textures.
//!
//! The lookup reads files, so `GmatLookup::find` runs on the background executor.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::gmat_install::{self, GmatInstall};
use crate::run_config::EngineConfig;
use crate::run_controller::RunController;
use crate::run_setup::LaunchSetup;

/// Where the app looks for the GMAT install. `RunAppConfig::from_env` fills it. Tests that build
/// a config by hand leave it out, so they never read this machine's folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmatLookup {
    /// The `GMAT_DATA` value, when it is set.
    pub env: Option<OsString>,
    /// The file that holds the saved install folder, when the settings folder is known.
    pub choice_file: Option<PathBuf>,
    /// The folders searched when neither `GMAT_DATA` nor a saved choice names an install.
    pub folders: Vec<PathBuf>,
}

impl GmatLookup {
    /// The lookup for this machine: `GMAT_DATA`, the saved choice, and the usual install folders.
    pub fn from_env() -> Self {
        Self {
            env: std::env::var_os(gmat_install::ENV_OVERRIDE),
            choice_file: gmat_install::saved_choice_path().ok(),
            folders: gmat_install::search_folders(std::env::var_os("HOME").as_deref()),
        }
    }

    /// Looks for the install in this lookup's order.
    pub fn find(&self) -> GmatInstall {
        let saved = self
            .choice_file
            .as_deref()
            .and_then(gmat_install::read_saved_choice);
        gmat_install::locate(self.env.as_deref(), saved.as_deref(), &self.folders)
    }
}

/// The install folder, when a valid install was found. None for every other result.
pub(crate) fn install_path(install: Option<&GmatInstall>) -> Option<&Path> {
    match install {
        Some(GmatInstall::Found(path)) => Some(path.as_path()),
        _ => None,
    }
}

/// The reason Run is blocked for want of GMAT data: no install was found, and the engine folder
/// has no data of its own. None when there is no lookup, no engine, an install, or engine data.
pub(crate) fn install_blocked_reason(
    install: Option<&GmatInstall>,
    engine: Option<&EngineConfig>,
) -> Option<String> {
    let install = install?;
    let engine = engine?;
    let message = install.message()?;
    if gmat_install::data_is_present(&gmat_install::data_dir(&engine.engine)) {
        return None;
    }
    Some(format!(
        "{message} Choose its folder in Settings, GMAT engine."
    ))
}

/// The text of the GMAT install row in Settings: the folder, or why there is none.
pub(crate) fn install_row_text(install: Option<&GmatInstall>) -> String {
    match install {
        None => "Not set".to_owned(),
        Some(GmatInstall::Found(path)) => path.display().to_string(),
        Some(other) => other.message().unwrap_or_default(),
    }
}

/// Checks a folder the user chose and saves it to `choice_file`. A folder that is not a valid
/// install is refused with its reason, and nothing is saved.
pub(crate) fn choose_install(choice_file: Option<&Path>, folder: &Path) -> Result<PathBuf, String> {
    match gmat_install::check_install(folder) {
        GmatInstall::Found(path) => {
            let file = choice_file.ok_or_else(|| {
                "The settings folder is not known, so the GMAT folder cannot be saved.".to_owned()
            })?;
            gmat_install::save_choice(file, &path)?;
            Ok(path)
        }
        other => Err(other.message().unwrap_or_default()),
    }
}

impl RunController {
    /// The engine and install that a session is built with.
    pub(crate) fn launch_setup(&self) -> LaunchSetup {
        LaunchSetup {
            engine: self.engine.clone(),
            install: self.install.clone(),
        }
    }

    /// The install folder in use, when a valid install was found.
    pub(crate) fn installed_folder(&self) -> Option<&Path> {
        install_path(self.install.as_ref())
    }

    /// The reason Run is blocked for want of GMAT data. See `install_blocked_reason`.
    pub(crate) fn install_block(&self) -> Option<String> {
        install_blocked_reason(self.install.as_ref(), self.engine.as_ref())
    }

    /// Applies a folder the user chose. A valid install is saved and becomes the install in use.
    /// An invalid folder is refused with its reason, and nothing changes.
    pub(crate) fn apply_chosen_folder(&mut self, folder: &Path) -> Result<(), String> {
        let choice_file = self
            .config
            .gmat_lookup
            .as_ref()
            .and_then(|lookup| lookup.choice_file.as_deref());
        let path = choose_install(choice_file, folder)?;
        self.install = Some(GmatInstall::Found(path));
        Ok(())
    }

    /// The samples folder: the install's, else the engine folder's. None when neither is set.
    pub(crate) fn samples_folder(&self) -> Option<PathBuf> {
        match self.installed_folder() {
            Some(install) => Some(gmat_install::samples_dir(install)),
            None => self
                .engine
                .as_ref()
                .map(|engine| crate::help_wiring::sample_missions::samples_dir(&engine.engine)),
        }
    }

    /// The folders a sample copy must not be written into: the engine folder and the install.
    pub(crate) fn protected_folders(&self) -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> = self
            .engine
            .as_ref()
            .map(|engine| engine.engine.clone())
            .into_iter()
            .collect();
        folders.extend(self.installed_folder().map(Path::to_path_buf));
        folders
    }
}
