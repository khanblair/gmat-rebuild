//! Run folders and saved records for one workspace.
//!
//! Layout: `<workspace>/.gmat-rebuild/runs/<id>/` holds `record.json` and a
//! copy of the script. The run host gets only `<id>/output/`, so a sandboxed
//! script cannot change the record.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use engine_client::{RunEnd, RunEvent};
use engine_protocol::EndStatus;
use futures::StreamExt;
use futures::channel::mpsc::Receiver;
use futures::executor::block_on;
use thiserror::Error;

use crate::action_fs::validate_mission_path;
use crate::action_types::{ActionError, MAX_FILE_BYTES, RESERVED_DIR};
use crate::atomic_write::{FileModePolicy, write_atomic};
use crate::audit::{sha256_hex, utc_now_rfc3339};
use crate::runs::{RunRecord, RunState, RunTracker};
use crate::script_facts::ScriptFacts;
use crate::workspace_guard::{check_workspace_root, home_folder};

const RUNS_DIR: &str = "runs";
const RECORD_FILE: &str = "record.json";
const SCRIPT_COPY_FILE: &str = "script-copy.script";
const OUTPUT_DIR: &str = "output";
/// Largest `record.json` that is written or read.
pub const MAX_RECORD_BYTES: u64 = 1024 * 1024;
/// Most run folders that `list` reads, newest first.
pub const MAX_LISTED_RUNS: usize = 1000;
const MAX_ID_CHARS: usize = 64;
const MAX_CREATE_ATTEMPTS: u32 = 1000;

/// Errors from the run store.
#[derive(Debug, Error)]
pub enum RunStoreError {
    #[error(transparent)]
    Action(#[from] ActionError),
    #[error("run id is not valid: {id}")]
    InvalidId { id: String },
    #[error("run not found: {id}")]
    NotFound { id: String },
    #[error("{} is a symbolic link, refused", path.display())]
    SymbolicLink { path: PathBuf },
    #[error("{} is not the expected kind of entry", path.display())]
    UnexpectedEntry { path: PathBuf },
    #[error("{} is larger than {limit} bytes", path.display())]
    TooLarge { path: PathBuf, limit: u64 },
    #[error("record {id} does not match its folder")]
    IdMismatch { id: String },
    #[error("no free run id after {0} attempts")]
    NoFreeId(u32),
    #[error("could not use {}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("record JSON is not valid: {0}")]
    Json(#[from] serde_json::Error),
}

/// A new run, ready to host. The record is saved in the `queued` state.
pub struct PreparedRun {
    pub record: RunRecord,
    pub facts: ScriptFacts,
    /// The original script. The host loads it here, so includes resolve as in GMAT.
    pub mission_path: PathBuf,
    /// The folder the run host writes to.
    pub output_dir: PathBuf,
}

/// Run records for one workspace.
pub struct RunStore {
    workspace: PathBuf,
}

impl RunStore {
    /// Opens the store. Refuses broad folders, as the action session does.
    pub fn open(workspace: impl AsRef<Path>) -> Result<Self, RunStoreError> {
        let path = workspace.as_ref();
        let root = fs::canonicalize(path).map_err(|source| io_error(path, source))?;
        if !root.is_dir() {
            return Err(RunStoreError::UnexpectedEntry { path: root });
        }
        check_workspace_root(&root, home_folder().as_deref())?;
        Ok(Self { workspace: root })
    }

    /// Creates a run folder for a mission and saves its queued record.
    pub fn create(&self, mission: &str) -> Result<PreparedRun, RunStoreError> {
        let validated = validate_mission_path(&self.workspace, mission)?;
        let script = read_bounded(&validated.resolved, MAX_FILE_BYTES)?;
        let mission_file = canonical(&validated.resolved)?;
        let mission_dir = canonical(
            validated
                .resolved
                .parent()
                .unwrap_or(self.workspace.as_path()),
        )?;
        let facts = ScriptFacts::analyze(&mission_dir, &mission_file, &script);
        let started = utc_now_rfc3339();
        let (id, run_dir) = self.make_run_dir(&started)?;
        let output_dir = run_dir.join(OUTPUT_DIR);
        fs::create_dir(&output_dir).map_err(|source| io_error(&output_dir, source))?;
        write_atomic(
            &run_dir.join(SCRIPT_COPY_FILE),
            &script,
            FileModePolicy::Private,
        )
        .map_err(|source| io_error(&run_dir, source))?;
        let record = RunRecord::queued(id, validated.relative, sha256_hex(&script), started);
        self.save(&record)?;
        Ok(PreparedRun {
            record,
            facts,
            mission_path: validated.resolved,
            output_dir,
        })
    }

    /// Saves a record atomically. The run folder must already exist.
    pub fn save(&self, record: &RunRecord) -> Result<(), RunStoreError> {
        let dir = self.run_dir(&record.id)?;
        let path = dir.join(RECORD_FILE);
        refuse_symlink(&path)?;
        let bytes = serde_json::to_vec_pretty(record)?;
        if bytes.len() as u64 > MAX_RECORD_BYTES {
            return Err(RunStoreError::TooLarge {
                path,
                limit: MAX_RECORD_BYTES,
            });
        }
        write_atomic(&path, &bytes, FileModePolicy::Private)
            .map_err(|source| io_error(&path, source))
    }

    /// Loads a record by id.
    pub fn load(&self, id: &str) -> Result<RunRecord, RunStoreError> {
        let dir = self.run_dir(id)?;
        let path = dir.join(RECORD_FILE);
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return Err(RunStoreError::NotFound { id: id.to_string() });
            }
            Err(source) => return Err(io_error(&path, source)),
        };
        if meta.file_type().is_symlink() {
            return Err(RunStoreError::SymbolicLink { path });
        }
        if !meta.is_file() {
            return Err(RunStoreError::UnexpectedEntry { path });
        }
        let record: RunRecord = serde_json::from_slice(&read_bounded(&path, MAX_RECORD_BYTES)?)?;
        if record.id != id {
            return Err(RunStoreError::IdMismatch { id: id.to_string() });
        }
        Ok(record)
    }

    /// Lists records, newest first. Skips any record that cannot be read.
    pub fn list(&self) -> Result<Vec<RunRecord>, RunStoreError> {
        let runs = self.workspace.join(RESERVED_DIR).join(RUNS_DIR);
        if !existing_dir(&self.workspace.join(RESERVED_DIR))? || !existing_dir(&runs)? {
            return Ok(Vec::new());
        }
        let entries = fs::read_dir(&runs).map_err(|source| io_error(&runs, source))?;
        let mut ids: Vec<String> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|source| io_error(&runs, source))?;
            if let Some(name) = entry.file_name().to_str().filter(|name| is_valid_id(name)) {
                ids.push(name.to_string());
            }
        }
        ids.sort_unstable_by(|a, b| b.cmp(a));
        ids.truncate(MAX_LISTED_RUNS);
        Ok(ids.iter().filter_map(|id| self.load(id).ok()).collect())
    }

    /// Makes `<workspace>/.gmat-rebuild/runs/<id>` with a new id.
    fn make_run_dir(&self, started: &str) -> Result<(String, PathBuf), RunStoreError> {
        let root = self.workspace.join(RESERVED_DIR);
        let runs = root.join(RUNS_DIR);
        ensure_dir(&root)?;
        ensure_dir(&runs)?;
        let stamp: String = started.chars().filter(char::is_ascii_digit).collect();
        for seq in 1..=MAX_CREATE_ATTEMPTS {
            let id = format!("{stamp}-{seq:04}");
            let dir = runs.join(&id);
            match fs::create_dir(&dir) {
                Ok(()) => return Ok((id, dir)),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
                Err(source) => return Err(io_error(&dir, source)),
            }
        }
        Err(RunStoreError::NoFreeId(MAX_CREATE_ATTEMPTS))
    }

    /// Returns the run folder for an id, after checking every folder on the way.
    fn run_dir(&self, id: &str) -> Result<PathBuf, RunStoreError> {
        if !is_valid_id(id) {
            return Err(RunStoreError::InvalidId { id: id.to_string() });
        }
        let root = self.workspace.join(RESERVED_DIR);
        let runs = root.join(RUNS_DIR);
        let dir = runs.join(id);
        if !existing_dir(&root)? || !existing_dir(&runs)? || !existing_dir(&dir)? {
            return Err(RunStoreError::NotFound { id: id.to_string() });
        }
        Ok(dir)
    }
}

/// Follows a run's events until it ends. Blocks, so call it from a worker thread.
///
/// Each event is applied to the tracker. The record is saved when the state
/// changes and at the end. If the channel closes before `Ended`, the run ends
/// as `run-error`. A save failure does not stop the drain, because dropping
/// the receiver would kill the host. The first save error is returned after
/// the final save.
pub fn follow(
    mut receiver: Receiver<RunEvent>,
    tracker: &Mutex<RunTracker>,
    store: &RunStore,
) -> Result<RunRecord, RunStoreError> {
    let mut first_error: Option<RunStoreError> = None;
    let mut last_saved = lock(tracker).state();
    let mut ended = false;
    while !ended {
        let Some(event) = block_on(receiver.next()) else {
            break;
        };
        ended = matches!(event, RunEvent::Ended(_));
        let snapshot = save_if_due(tracker, &event, &mut last_saved, ended);
        save_snapshot(store, snapshot, &mut first_error);
    }
    if !ended {
        let closed = RunEvent::Ended(RunEnd {
            status: EndStatus::RunError,
            engine_status: None,
            plot_points_dropped: 0,
            reason: Some("event channel closed before the run ended".to_string()),
        });
        let snapshot = save_if_due(tracker, &closed, &mut last_saved, true);
        save_snapshot(store, snapshot, &mut first_error);
    }
    let record = lock(tracker).record().clone();
    match first_error {
        Some(err) => Err(err),
        None => Ok(record),
    }
}

/// Applies the event and returns a snapshot to save, if one is due.
fn save_if_due(
    tracker: &Mutex<RunTracker>,
    event: &RunEvent,
    last_saved: &mut RunState,
    force: bool,
) -> Option<RunRecord> {
    let mut guard = lock(tracker);
    guard.apply(event);
    let state = guard.state();
    if state == *last_saved && !force {
        return None;
    }
    *last_saved = state;
    Some(guard.record().clone())
}

fn save_snapshot(
    store: &RunStore,
    snapshot: Option<RunRecord>,
    first_error: &mut Option<RunStoreError>,
) {
    if let Some(err) = snapshot.and_then(|record| store.save(&record).err()) {
        first_error.get_or_insert(err);
    }
}

fn lock(tracker: &Mutex<RunTracker>) -> MutexGuard<'_, RunTracker> {
    tracker.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_CHARS
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn io_error(path: &Path, source: io::Error) -> RunStoreError {
    RunStoreError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn canonical(path: &Path) -> Result<PathBuf, RunStoreError> {
    fs::canonicalize(path).map_err(|source| io_error(path, source))
}

/// Refuses a symbolic link at `path`. A missing path is fine.
fn refuse_symlink(path: &Path) -> Result<(), RunStoreError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(RunStoreError::SymbolicLink {
            path: path.to_path_buf(),
        }),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(io_error(path, source)),
    }
}

/// Returns true for a folder, false when missing. A symbolic link or another
/// kind of entry is an error.
fn existing_dir(path: &Path) -> Result<bool, RunStoreError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(RunStoreError::SymbolicLink {
            path: path.to_path_buf(),
        }),
        Ok(meta) if meta.is_dir() => Ok(true),
        Ok(_) => Err(RunStoreError::UnexpectedEntry {
            path: path.to_path_buf(),
        }),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(io_error(path, source)),
    }
}

/// Makes one folder (not its parents) if it is missing, and checks it.
fn ensure_dir(path: &Path) -> Result<(), RunStoreError> {
    if !existing_dir(path)? {
        match fs::create_dir(path) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(source) => return Err(io_error(path, source)),
        }
    }
    existing_dir(path).map(|_| ())
}

/// Reads a regular file of at most `limit` bytes.
fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, RunStoreError> {
    let file = File::open(path).map_err(|source| io_error(path, source))?;
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| io_error(path, source))?;
    if bytes.len() as u64 > limit {
        return Err(RunStoreError::TooLarge {
            path: path.to_path_buf(),
            limit,
        });
    }
    Ok(bytes)
}
