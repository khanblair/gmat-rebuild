//! The engine's describe catalog for an action session. The session keeps the catalog after
//! the first good answer. The describe host writes its logs into a folder under the reserved
//! folder, which is made through folder handles and emptied after each call.

use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;

use engine_client::LaunchConfig;

use crate::action_types::RESERVED_DIR;
use crate::actions::ActionSession;
use crate::dir_handle::Root;
use crate::engine_catalog::{Catalog, CatalogError, EngineCatalog};

/// The folder under the reserved folder that the describe host writes into.
const DESCRIBE_DIR: &str = "describe";

impl ActionSession {
    /// The workspace folder the session works in.
    #[must_use]
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    /// Whether the session has engine paths, so a catalog can be asked for.
    #[must_use]
    pub fn has_engine(&self) -> bool {
        self.engine.is_some()
    }

    /// The engine's describe catalog. Blocking: it can start the engine host, so call it off
    /// the interface thread. The first call builds the catalog from the engine paths and
    /// `mission`; the engine only starts with that script and does not read it. Later calls
    /// return the kept answer.
    pub fn engine_catalog(&self, mission: &Path) -> Result<Arc<Catalog>, CatalogError> {
        let Some((host, dir)) = self.engine.clone() else {
            return Err(CatalogError::NotConfigured);
        };
        let describe = self.workspace.join(RESERVED_DIR).join(DESCRIBE_DIR);
        let catalog = self.catalog.get_or_init(|| {
            let config = LaunchConfig::new(host, dir, mission.to_path_buf(), describe, true);
            Arc::new(EngineCatalog::engine(Some(config)))
        });
        make_describe_folder(&self.workspace).map_err(CatalogError::Folder)?;
        let answer = catalog.catalog();
        empty_describe_folder(&self.workspace);
        answer
    }
}

/// The folder parts below the workspace root.
fn describe_parts() -> [OsString; 2] {
    [OsString::from(RESERVED_DIR), OsString::from(DESCRIBE_DIR)]
}

/// Makes the describe folder if it is missing.
fn make_describe_folder(workspace: &Path) -> Result<(), String> {
    let root = Root::open(workspace).map_err(|err| format!("{err:?}"))?;
    root.folder(&describe_parts(), true)
        .map(|_| ())
        .map_err(|err| format!("{err:?}"))
}

/// Removes the files the describe host left in the folder. The folder itself stays. Errors
/// are ignored: a leftover file is harmless and the next call tries again.
fn empty_describe_folder(workspace: &Path) {
    let Ok(root) = Root::open(workspace) else {
        return;
    };
    let Ok(folder) = root.folder(&describe_parts(), false) else {
        return;
    };
    let Ok(entries) = folder.list() else {
        return;
    };
    for (name, _) in entries {
        let _ = folder.remove(&name);
    }
}
