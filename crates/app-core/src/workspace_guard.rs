//! Refuses workspace folders too broad for the agent and MCP boundary.

use std::fs;
use std::path::{Path, PathBuf};

use crate::action_types::ActionError;

/// Returns the home folder from `HOME`, canonicalized when it exists.
pub(crate) fn home_folder() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    Some(fs::canonicalize(&home).unwrap_or(home))
}

/// Refuses `/`, the home folder and any parent of the home folder.
///
/// Both paths must already be canonical. The function does not touch the
/// file system or the environment, so tests can pass any home folder.
pub fn check_workspace_root(workspace: &Path, home: Option<&Path>) -> Result<(), ActionError> {
    let is_root = workspace.parent().is_none();
    let contains_home = home.is_some_and(|home| home.starts_with(workspace));
    if is_root || home.is_none() || contains_home {
        return Err(ActionError::WorkspaceTooBroad {
            path: workspace.display().to_string(),
        });
    }
    Ok(())
}
