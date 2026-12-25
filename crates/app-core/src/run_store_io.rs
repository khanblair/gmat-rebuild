//! Record file steps for run folders, through folder handles.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use crate::action_types::RESERVED_DIR;
use crate::atomic_write::FileModePolicy;
use crate::dir_handle::{HandleError, Root};
use crate::run_lock::{self, RunLock};
use crate::run_store::{OUTPUT_DIR, RECORD_FILE, RUNS_DIR, RunStoreError};

/// Most attempts to find a free run id.
const MAX_CREATE_ATTEMPTS: u32 = 1000;
/// File name of the script copy kept in each run folder.
const SCRIPT_COPY_FILE: &str = "script-copy.script";

/// Folder parts from the workspace root down to run `id`, plus `extra` below it.
fn run_parts(id: &str, extra: Option<&str>) -> Vec<OsString> {
    let mut parts = vec![
        OsString::from(RESERVED_DIR),
        OsString::from(RUNS_DIR),
        OsString::from(id),
    ];
    if let Some(name) = extra {
        parts.push(OsString::from(name));
    }
    parts
}

fn record_path(workspace: &Path, id: &str) -> PathBuf {
    workspace
        .join(RESERVED_DIR)
        .join(RUNS_DIR)
        .join(id)
        .join(RECORD_FILE)
}

/// Reads the record of run `id`. `None` when the record is missing. A record over `limit` bytes is an error.
pub(crate) fn read_record(
    workspace: &Path,
    id: &str,
    limit: u64,
) -> Result<Option<Vec<u8>>, RunStoreError> {
    let path = record_path(workspace, id);
    let root = Root::open(workspace).map_err(|err| handle_error(&path, err))?;
    let folder = match root.folder(&run_parts(id, None), false) {
        Ok(folder) => folder,
        Err(HandleError::NotFound) => return Ok(None),
        Err(err) => return Err(handle_error(&path, err)),
    };
    let Some(bytes) = folder
        .read(OsStr::new(RECORD_FILE), limit.saturating_add(1))
        .map_err(|err| handle_error(&path, err))?
    else {
        return Ok(None);
    };
    if bytes.len() as u64 > limit {
        return Err(RunStoreError::TooLarge { path, limit });
    }
    Ok(Some(bytes))
}

/// Writes the record of run `id` atomically. The run folder must hold the `output`
/// folder that `create` made, so a record can only be saved into a run of this store.
pub(crate) fn write_record(workspace: &Path, id: &str, bytes: &[u8]) -> Result<(), RunStoreError> {
    let path = record_path(workspace, id);
    let root = Root::open(workspace).map_err(|err| handle_error(&path, err))?;
    let folder = root
        .folder(&run_parts(id, None), false)
        .map_err(|err| handle_error(&path, err))?;
    root.folder(&run_parts(id, Some(OUTPUT_DIR)), false)
        .map_err(|err| handle_error(&path, err))?;
    folder
        .write_checked(OsStr::new(RECORD_FILE), bytes, FileModePolicy::Private)
        .map_err(|err| handle_error(&path, err))
}

/// Makes a new run folder with its `output` folder and a copy of the script.
/// Returns the new run id and the lock of its folder. Every step goes through folder handles.
pub(crate) fn create_run_folder(
    workspace: &Path,
    started: &str,
    script: &[u8],
) -> Result<(String, RunLock), RunStoreError> {
    let runs_path = workspace.join(RESERVED_DIR).join(RUNS_DIR);
    let root = Root::open(workspace).map_err(|err| handle_error(&runs_path, err))?;
    let runs = root
        .folder(
            &[OsString::from(RESERVED_DIR), OsString::from(RUNS_DIR)],
            true,
        )
        .map_err(|err| handle_error(&runs_path, err))?;
    // Held until the new folder is locked, so a delete never meets it unlocked.
    let _runs = hold(runs.reopen(), &runs_path)?;
    let stamp: String = started.chars().filter(char::is_ascii_digit).collect();
    for seq in 1..=MAX_CREATE_ATTEMPTS {
        let id = format!("{stamp}-{seq:04}");
        match runs.make_dir(OsStr::new(&id)) {
            Ok(()) => {
                let folder_path = runs_path.join(&id);
                let held = hold(runs.open_dir(OsStr::new(&id)), &folder_path)?;
                let run = root
                    .folder(&run_parts(&id, None), false)
                    .map_err(|err| handle_error(&folder_path, err))?;
                run.make_dir(OsStr::new(OUTPUT_DIR))
                    .map_err(|err| handle_error(&folder_path.join(OUTPUT_DIR), err))?;
                run.write_checked(
                    OsStr::new(SCRIPT_COPY_FILE),
                    script,
                    FileModePolicy::Private,
                )
                .map_err(|err| handle_error(&folder_path.join(SCRIPT_COPY_FILE), err))?;
                return Ok((id, held));
            }
            Err(HandleError::Exists) => {}
            Err(err) => return Err(handle_error(&runs_path.join(&id), err)),
        }
    }
    Err(RunStoreError::NoFreeId(MAX_CREATE_ATTEMPTS))
}

/// Locks an opened folder of the run at `path`, and waits while a delete has it.
fn hold(folder: Result<File, HandleError>, path: &Path) -> Result<RunLock, RunStoreError> {
    let folder = folder.map_err(|err| handle_error(path, err))?;
    run_lock::lock(folder).map_err(|source| RunStoreError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Maps a folder-handle error to a run store error for `path`.
pub(crate) fn handle_error(path: &Path, err: HandleError) -> RunStoreError {
    let path = path.to_path_buf();
    match err {
        HandleError::SymbolicLink => RunStoreError::SymbolicLink { path },
        HandleError::Changed => RunStoreError::FileChanged { path },
        HandleError::NotRegular => RunStoreError::UnexpectedEntry { path },
        HandleError::NotFound => RunStoreError::Io {
            path,
            source: io::Error::from(io::ErrorKind::NotFound),
        },
        HandleError::Exists => RunStoreError::Io {
            path,
            source: io::Error::from(io::ErrorKind::AlreadyExists),
        },
        HandleError::Io(source) => RunStoreError::Io { path, source },
    }
}
