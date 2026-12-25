//! Run folders and saved records for one workspace.
//!
//! Layout: `<workspace>/.gmat-rebuild/runs/<id>/` holds `record.json` and a
//! copy of the script. The run host gets only `<id>/output/`, so a sandboxed
//! script cannot change the record.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use thiserror::Error;

pub use crate::run_follow::follow;

use crate::action_fs::validate_mission_path;
use crate::action_types::{ActionError, MAX_FILE_BYTES, RESERVED_DIR};
use crate::audit::{sha256_hex, utc_now_rfc3339};
pub use crate::run_lock::RunLock;
use crate::run_store_io::{create_run_folder, read_record, write_record};
use crate::runs::RunRecord;
use crate::script_facts::ScriptFacts;
use crate::workspace_guard::{check_workspace_root, home_folder};

pub(crate) const RUNS_DIR: &str = "runs";
pub(crate) const RECORD_FILE: &str = "record.json";
pub(crate) const OUTPUT_DIR: &str = "output";
/// Largest `record.json` that is written or read.
pub const MAX_RECORD_BYTES: u64 = 1024 * 1024;
/// Most run folders that `list` reads, newest first.
pub const MAX_LISTED_RUNS: usize = 1000;
const MAX_ID_CHARS: usize = 64;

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
    #[error("file changed since inspection: {}", path.display())]
    FileChanged { path: PathBuf },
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
    /// Keeps the run folder from being deleted. Hold it for as long as the run lives.
    pub lock: Option<RunLock>,
}

/// The source files checked before a run folder is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunInspection {
    /// Mission path relative to the workspace.
    mission: String,
    script_sha256: String,
    include_hashes: Vec<(PathBuf, String)>,
    resolved_mission: PathBuf,
}

impl RunInspection {
    /// Mission path relative to the workspace.
    pub fn mission(&self) -> &str {
        &self.mission
    }

    /// SHA-256 of the mission script, as hex.
    pub fn script_sha256(&self) -> &str {
        &self.script_sha256
    }

    /// Include paths and their SHA-256 hashes, as hex.
    pub fn include_hashes(&self) -> &[(PathBuf, String)] {
        &self.include_hashes
    }

    /// The mission's canonical path on disk.
    pub fn resolved_mission(&self) -> &Path {
        &self.resolved_mission
    }
}

/// Run records for one workspace.
pub struct RunStore {
    workspace: PathBuf,
    sources: Mutex<HashMap<String, SourceSnapshot>>,
}

#[derive(Clone)]
struct SourceSnapshot {
    mission: PathBuf,
    digest: String,
    includes: Vec<(PathBuf, String)>,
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
        Ok(Self {
            workspace: root,
            sources: Mutex::new(HashMap::new()),
        })
    }

    /// Reads and hashes a mission without creating a run folder.
    pub fn inspect(&self, mission: &str) -> Result<RunInspection, RunStoreError> {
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
        Ok(RunInspection {
            mission: validated.relative,
            script_sha256: sha256_hex(&script),
            include_hashes: facts.include_hashes().to_vec(),
            resolved_mission: mission_file,
        })
    }

    /// Creates a run folder for a mission and saves its queued record.
    pub fn create(&self, mission: &str) -> Result<PreparedRun, RunStoreError> {
        let inspection = self.inspect(mission)?;
        self.create_from_inspection(&inspection)
    }

    /// Rechecks an inspection, then creates the run folder and queued record.
    /// No folder is made when the script or an include has changed.
    pub fn create_from_inspection(
        &self,
        inspection: &RunInspection,
    ) -> Result<PreparedRun, RunStoreError> {
        self.create_with_plugins(inspection, engine_client::plugins_off())
    }

    /// As `create_from_inspection`, with the turned-off plugins the run was checked with.
    pub(crate) fn create_with_plugins(
        &self,
        inspection: &RunInspection,
        plugins_off: Vec<String>,
    ) -> Result<PreparedRun, RunStoreError> {
        let validated = validate_mission_path(&self.workspace, &inspection.mission)?;
        let mission_file = canonical(&validated.resolved)?;
        if mission_file != inspection.resolved_mission {
            return Err(RunStoreError::FileChanged {
                path: inspection.resolved_mission.clone(),
            });
        }
        let script = read_bounded(&mission_file, MAX_FILE_BYTES)?;
        if sha256_hex(&script) != inspection.script_sha256 {
            return Err(RunStoreError::FileChanged { path: mission_file });
        }
        for (path, digest) in &inspection.include_hashes {
            if !source_matches(path, digest, crate::script_facts::MAX_INCLUDE_BYTES) {
                return Err(RunStoreError::FileChanged { path: path.clone() });
            }
        }
        let mission_dir = canonical(
            validated
                .resolved
                .parent()
                .unwrap_or(self.workspace.as_path()),
        )?;
        let facts = ScriptFacts::analyze(&mission_dir, &mission_file, &script);
        let started = utc_now_rfc3339();
        let (id, held) = create_run_folder(&self.workspace, &started, &script)?;
        let output_dir = self
            .workspace
            .join(RESERVED_DIR)
            .join(RUNS_DIR)
            .join(&id)
            .join(OUTPUT_DIR);
        let mut record = RunRecord::queued(id, validated.relative, sha256_hex(&script), started);
        record.plugins_off = plugins_off;
        self.save(&record)?;
        lock(&self.sources).insert(
            record.id.clone(),
            SourceSnapshot {
                mission: mission_file.clone(),
                digest: record.script_sha256.clone(),
                includes: inspection.include_hashes.clone(),
            },
        );
        Ok(PreparedRun {
            record,
            facts,
            mission_path: mission_file,
            output_dir,
            lock: Some(held),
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
        write_record(&self.workspace, &record.id, &bytes)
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
        let bytes = read_record(&self.workspace, id, MAX_RECORD_BYTES)?
            .ok_or_else(|| RunStoreError::NotFound { id: id.to_string() })?;
        let record: RunRecord = serde_json::from_slice(&bytes)?;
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

    /// Returns the run folder for an id, after checking every folder on the way.
    pub(crate) fn run_dir(&self, id: &str) -> Result<PathBuf, RunStoreError> {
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

    pub(crate) fn source_change_reason(&self, id: &str) -> Option<&'static str> {
        let Some(snapshot) = lock(&self.sources).remove(id) else {
            return Some("run source snapshot is unavailable");
        };
        if !source_matches(&snapshot.mission, &snapshot.digest, MAX_FILE_BYTES) {
            return Some("mission script changed during the run");
        }
        if snapshot.includes.iter().any(|(path, digest)| {
            !source_matches(path, digest, crate::script_facts::MAX_INCLUDE_BYTES)
        }) {
            return Some("included script changed during the run");
        }
        None
    }
}

fn source_matches(path: &Path, digest: &str, limit: u64) -> bool {
    if fs::canonicalize(path).ok().as_deref() != Some(path) {
        return false;
    }
    read_bounded(path, limit).is_ok_and(|bytes| sha256_hex(&bytes) == digest)
}

pub(crate) fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn is_valid_id(id: &str) -> bool {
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
pub(crate) fn existing_dir(path: &Path) -> Result<bool, RunStoreError> {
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

/// Reads a regular file of at most `limit` bytes. Any other kind of entry is
/// refused before it is opened, because opening a FIFO blocks until a writer
/// appears.
fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, RunStoreError> {
    let meta = fs::metadata(path).map_err(|source| io_error(path, source))?;
    if !meta.is_file() {
        return Err(RunStoreError::UnexpectedEntry {
            path: path.to_path_buf(),
        });
    }
    let file = File::open(path).map_err(|source| io_error(path, source))?;
    let opened = file.metadata().map_err(|source| io_error(path, source))?;
    if !opened.is_file() {
        return Err(RunStoreError::UnexpectedEntry {
            path: path.to_path_buf(),
        });
    }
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
