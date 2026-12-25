//! Deletes every saved run of one workspace, for "Delete all sessions and runs" in Settings.
//!
//! A run folder that a runner holds, in this process or another, refuses the whole delete.
//! Only folders with a valid run id under `<workspace>/.gmat-rebuild/runs` are removed. A link
//! at `.gmat-rebuild`, at `runs` or at a run folder refuses the whole delete before anything is
//! removed. Inside a run folder a link is removed as a link and never followed, because the run
//! host makes links of its own in `output/.engine-paths`. Every step goes through folder
//! handles. The audit log is not in these folders, so it stays.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, MutexGuard};

use rustix::fs::FileType;
use thiserror::Error;

use crate::action_dispatch::SessionState;
use crate::action_types::{ActionError, RESERVED_DIR};
use crate::actions::ActionSession;
use crate::audit::{Actor, ArgumentDigest, AuditEvent, AuditLog, AuditResult};
use crate::dir_handle::{HandleError, Root};
use crate::permissions::Decision;
use crate::run_lock::{self, RunLock};
use crate::run_store::{RUNS_DIR, RunStoreError, is_valid_id};
use crate::run_store_io::handle_error;

/// Deepest folder below the workspace that is emptied. Run output is a few levels deep.
const MAX_DEPTH: usize = 32;
/// Tries to remove a run folder that a closing host still writes to.
const REMOVE_TRIES: u32 = 3;

/// What a delete that went through did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedRuns {
    pub removed: usize,
    /// Why the audit line after the delete could not be written. The runs are gone.
    pub audit_problem: Option<String>,
}

/// Why the runs could not be deleted.
#[derive(Debug, Error)]
pub enum RunDeleteError {
    #[error("a run is active: stop it or wait for it to end")]
    RunActive,
    #[error(transparent)]
    Store(#[from] RunStoreError),
    #[error(transparent)]
    Action(#[from] ActionError),
    /// The delete stopped after it began to remove files.
    #[error("removed {removed} of {total} runs, then stopped: {source}")]
    Partial {
        removed: usize,
        total: usize,
        source: RunStoreError,
    },
}

impl ActionSession {
    /// How many run folders the workspace holds, including ones whose record cannot be read.
    pub fn run_folder_count(&self) -> Result<usize, RunDeleteError> {
        Ok(run_folders(&self.workspace)?.len())
    }

    /// Records a delete the window refused before it asked for one, such as during a run.
    pub fn note_delete_refused(&self) {
        let Ok(audit) = self.lock_state().map(|state| Arc::clone(&state.audit)) else {
            return;
        };
        // The refusal stands. A log that cannot take it changes nothing.
        let _ = record(&audit, Decision::Refuse, AuditResult::Refused);
    }

    /// Deletes every saved run of this workspace and says how many there were. Nothing is
    /// deleted while a run is live or reserved.
    ///
    /// This is for the user's own click. It is not an action, so no agent or MCP client can
    /// call it. The audit log gets a line before the delete and one with its result. When the
    /// first line cannot be written, nothing is deleted.
    pub fn delete_all_runs(&self) -> Result<DeletedRuns, RunDeleteError> {
        let audit = Arc::clone(&self.lock_state()?.audit);
        record(&audit, Decision::Allow, AuditResult::Recorded)?;
        let deleted = self.delete_free_runs();
        if matches!(deleted, Err(RunDeleteError::RunActive)) {
            // The refusal is the answer. A log that cannot take it changes nothing.
            let _ = record(&audit, Decision::Refuse, AuditResult::Refused);
            return Err(RunDeleteError::RunActive);
        }
        let result = if deleted.is_ok() {
            AuditResult::Succeeded
        } else {
            AuditResult::Failed
        };
        let after = record(&audit, Decision::Allow, result);
        Ok(DeletedRuns {
            removed: deleted?,
            audit_problem: after.err().map(|err| err.to_string()),
        })
    }

    /// Deletes the run folders, unless a run is live here or in another process.
    fn delete_free_runs(&self) -> Result<usize, RunDeleteError> {
        // The folders are looked at first: an idle session drops its kept host and messages,
        // which a refused delete must not lose.
        let held = hold_free_runs(&self.workspace)?;
        // The state lock is not held here: a run start takes it before it takes a run slot.
        let registry = self.runs.registry();
        // With no `runs` folder nothing is held, so nothing is listed either: another process
        // may be making the first run right now.
        let deleted = registry.while_idle(|| match &held {
            Some(_) => delete_run_folders(&self.workspace),
            None => Ok(0),
        });
        deleted.unwrap_or(Err(RunDeleteError::RunActive))
    }

    fn lock_state(&self) -> Result<MutexGuard<'_, SessionState>, ActionError> {
        self.state.lock().map_err(|_| ActionError::LockPoisoned)
    }
}

/// One audit line of the delete. It is always the user's.
fn record(audit: &AuditLog, decision: Decision, result: AuditResult) -> Result<(), ActionError> {
    audit.record(AuditEvent {
        actor: Actor::User,
        action: "run.delete_all".to_owned(),
        arg_digest: ArgumentDigest::of_str("all"),
        decision,
        result,
    })?;
    Ok(())
}

/// The names of the run folders, oldest first, after checking every folder on the way to them.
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
    ids.sort();
    Ok(ids)
}

/// Locks the `runs` folder, so that no run folder is made until the lock is dropped, and
/// refuses when a runner holds any run folder in it. `None` when there is no `runs` folder.
fn hold_free_runs(workspace: &Path) -> Result<Option<RunLock>, RunDeleteError> {
    let runs_path = runs_path(workspace);
    let failed = |err| handle_error(&runs_path, err);
    let io_failed = |source| RunStoreError::Io {
        path: runs_path.clone(),
        source,
    };
    let root = Root::open(workspace).map_err(failed)?;
    let runs = match root.folder(&run_parts(), false) {
        Ok(folder) => folder,
        Err(HandleError::NotFound) => return Ok(None),
        Err(err) => return Err(failed(err).into()),
    };
    let held = run_lock::lock(runs.reopen().map_err(failed)?).map_err(io_failed)?;
    // One folder at a time: only a new folder can become locked, and none is made now.
    for id in run_folders(workspace)? {
        let folder = runs.open_dir(&id).map_err(failed)?;
        if run_lock::try_lock(folder).map_err(io_failed)?.is_none() {
            return Err(RunDeleteError::RunActive);
        }
    }
    Ok(Some(held))
}

fn delete_run_folders(workspace: &Path) -> Result<usize, RunDeleteError> {
    let ids = run_folders(workspace)?;
    let runs_path = runs_path(workspace);
    let root = Root::open(workspace).map_err(|err| handle_error(&runs_path, err))?;
    for (removed, id) in ids.iter().enumerate() {
        remove_run_folder(&root, id, &runs_path.join(id)).map_err(|source| {
            RunDeleteError::Partial {
                removed,
                total: ids.len(),
                source,
            }
        })?;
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
