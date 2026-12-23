//! The user's GMAT install folder: the folder that holds `data`, `samples` and `docs`.
//! The engine reads its data from `<install>/data`, and its help pages come from
//! `<install>/docs/help/html` when that folder exists.

use std::path::{Path, PathBuf};

use engine_client::LaunchConfig;

use crate::help_library::HelpLibrary;

/// The data folder of an install, `<install>/data`, or None without an install.
pub(crate) fn data_dir_of(install: Option<&Path>) -> Option<PathBuf> {
    install.map(|folder| folder.join("data"))
}

/// Gives a launch config the data folder it is given, when there is one.
pub(crate) fn with_data_dir(config: LaunchConfig, data_dir: Option<&Path>) -> LaunchConfig {
    match data_dir {
        Some(dir) => config.with_data_dir(dir.to_path_buf()),
        None => config,
    }
}

/// The help pages: `<install>/docs/help/html` when that folder exists, else the engine
/// folder's pages. None when there is neither.
pub(crate) fn help_library(
    install: Option<&Path>,
    engine_dir: Option<&Path>,
) -> Option<HelpLibrary> {
    if let Some(folder) = install {
        let help = folder.join("docs").join("help").join("html");
        if help.is_dir() {
            return Some(HelpLibrary::open(help));
        }
    }
    engine_dir.map(HelpLibrary::from_engine_dir)
}
