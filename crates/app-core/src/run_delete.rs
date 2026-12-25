//! Deletes every saved run of one workspace, for "Delete all sessions and runs" in Settings.
//!
//! Only folders with a valid run id under `<workspace>/.gmat-rebuild/runs` are removed. A link
//! at `.gmat-rebuild`, at `runs` or at a run folder refuses the whole delete before anything is
//! removed. Inside a run folder a link is removed as a link and never followed, because the run
//! host makes links of its own in `output/.engine-paths`. Every step goes through folder
//! handles. The audit log is not in these folders, so it stays.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::MutexGuard;

use rustix::fs::FileType;
use thiserror::Error;

use crate::action_dispatch::{AuditCtx, SessionState};
use crate::action_types::{ActionError, RESERVED_DIR};
use crate::actions::ActionSession;
use crate::audit::{Actor, ArgumentDigest, AuditResult};
use crate::dir_handle::{HandleError, Root};
use crate::permissions::Decision;
use crate::run_store::{RUNS_DIR, RunStoreError, is_valid_id};
use crate::run_store_io::handle_error;

/// Deepest folder below the workspace that is emptied. Run output is a few levels deep.
const MAX_DEPTH: usize = 32;
/// Tries to remove a run folder that a closing host still writes to.
const REMOVE_TRIES: u32 = 3;

/// Why the runs could not be deleted.
#[derive(Debug, Error)]
pub enum RunDeleteError {
    #[error("a run is active: stop it or wait for it to end")]
    RunActive,
    #[error(transparent)]
    Store(#[from] RunStoreError),
    #[error(transparent)]
    Action(#[from] ActionError),
}

impl ActionSession {
    /// How many run folders the workspace holds, including ones whose record cannot be read.
    pub fn run_folder_count(&self) -> Result<usize, RunDeleteError> {
        Ok(run_folders(&self.workspace)?.len())
    }

    /// Deletes every saved run of this workspace and returns how many there were. Nothing is
    /// deleted while a run is live or reserved.
    ///
    /// This is for the user's own click. It is not an action, so no agent or MCP client can
    /// call it. The audit log records it.
    pub fn delete_all_runs(&self) -> Result<usize, RunDeleteError> {
        self.lock_state()?
            .audit
            .ensure_writable()
            .map_err(ActionError::from)?;
        // The state lock is not held here: a run start takes it before it takes a run slot.
        let deleted = self
            .runs
            .registry()
            .while_idle(|| delete_run_folders(&self.workspace))
            .ok_or(RunDeleteError::RunActive)?;
        let digest = ArgumentDigest::of_str("all");
        let ctx = AuditCtx {
            actor: Actor::User,
            action: "run.delete_all",
            arg_digest: &digest,
        };
        let result = if deleted.is_ok() {
            AuditResult::Succeeded
        } else {
            AuditResult::Failed
        };
        self.lock_state()?
            .record_audit(&ctx, Decision::Allow, result)?;
        Ok(deleted?)
    }

    fn lock_state(&self) -> Result<MutexGuard<'_, SessionState>, ActionError> {
        self.state.lock().map_err(|_| ActionError::LockPoisoned)
    }
}

/// The names of the run folders, after checking every folder on the way to them.
fn run_folders(workspace: &Path) -> Result<Vec<OsString>, RunStoreError> {
    let runs_path = runs_path(workspace);
    let root = Root::open(workspace).map_err(|err| handle_error(&runs_path, err))?;
    let folder = match root.folder(&run_parts(), false) {
        Ok(folder) => folder,
        Err(HandleError::NotFound) => return Ok(Vec::new()),
        Err(err) => return Err(handle_error(&runs_path, err)),
    };
    let mut ids = Vec::new();
    for (name, kind) in folder.list().map_err(|err| handle_error(&runs_path, err))? {
        if !name.to_str().is_some_and(is_valid_id) {
            continue;
        }
        match kind {
            FileType::Directory => ids.push(name),
            FileType::Symlink => {
                return Err(RunStoreError::SymbolicLink {
                    path: runs_path.join(name),
                });
            }
            _ => {}
        }
    }
    Ok(ids)
}

fn delete_run_folders(workspace: &Path) -> Result<usize, RunStoreError> {
    let ids = run_folders(workspace)?;
    let runs_path = runs_path(workspace);
    let root = Root::open(workspace).map_err(|err| handle_error(&runs_path, err))?;
    for id in &ids {
        remove_run_folder(&root, id, &runs_path.join(id))?;
    }
    Ok(ids.len())
}

fn remove_run_folder(root: &Root, id: &OsStr, path: &Path) -> Result<(), RunStoreError> {
    let mut tries = 0;
    loop {
        tries += 1;
        let mut parts = run_parts();
        parts.push(id.to_os_string());
        empty_folder(root, &mut parts, path)?;
        let removed = root
            .folder(&run_parts(), false)
            .and_then(|runs| runs.remove_dir(id));
        match removed {
            Ok(()) => return Ok(()),
            Err(HandleError::Io(err))
                if err.kind() == io::ErrorKind::DirectoryNotEmpty && tries < REMOVE_TRIES => {}
            Err(err) => return Err(handle_error(path, err)),
        }
    }
}

/// Removes everything inside the folder at `parts`. The folder is opened again for each step,
/// so only a few handles are open at any depth.
fn empty_folder(root: &Root, parts: &mut Vec<OsString>, path: &Path) -> Result<(), RunStoreError> {
    if parts.len() > MAX_DEPTH {
        return Err(RunStoreError::UnexpectedEntry {
            path: path.to_path_buf(),
        });
    }
    let fail = |err| handle_error(path, err);
    let entries = root
        .folder(parts, false)
        .and_then(|folder| folder.list())
        .map_err(fail)?;
    for (name, kind) in entries {
        if kind == FileType::Directory {
            parts.push(name.clone());
            empty_folder(root, parts, &path.join(&name))?;
            parts.pop();
            root.folder(parts, false)
                .and_then(|folder| folder.remove_dir(&name))
                .map_err(fail)?;
        } else {
            // A link is removed here as a link. Its target is not touched.
            root.folder(parts, false)
                .and_then(|folder| folder.remove(&name))
                .map_err(fail)?;
        }
    }
    Ok(())
}

fn run_parts() -> Vec<OsString> {
    vec![OsString::from(RESERVED_DIR), OsString::from(RUNS_DIR)]
}

fn runs_path(workspace: &Path) -> PathBuf {
    workspace.join(RESERVED_DIR).join(RUNS_DIR)
}
