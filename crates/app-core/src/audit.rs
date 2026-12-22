//! Append-only JSON-lines audit log with size rotation, export and user-only clear.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::atomic_write::{FileModePolicy, write_atomic};
use crate::audit_rotation::{existing_rotated_files, log_files_oldest_first, rotate_files};
use crate::permissions::Decision;

/// Default maximum size of the active audit log file before rotation (10 MiB).
pub const DEFAULT_MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
/// Default number of rotated audit files to keep.
pub const DEFAULT_MAX_ROTATED_FILES: usize = 5;

/// Who initiated an audited action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Actor {
    User,
    Agent,
    Mcp,
    System,
}

/// Outcome recorded for an audited action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AuditResult {
    Succeeded,
    Failed,
    Refused,
    Cancelled,
    PendingApproval,
    Recorded,
}

/// Lowercase hex SHA-256 digest of action arguments.
///
/// Using a digest avoids storing raw arguments, keys or file contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ArgumentDigest(pub(crate) String);

impl ArgumentDigest {
    pub fn of_bytes(bytes: &[u8]) -> Self {
        Self(sha256_hex(bytes))
    }

    pub fn of_str(value: &str) -> Self {
        Self::of_bytes(value.as_bytes())
    }

    pub fn of_json(value: &serde_json::Value) -> Result<Self, AuditError> {
        let encoded = serde_json::to_vec(value).map_err(|source| AuditError::Serialize {
            context: "argument json",
            source,
        })?;
        Ok(Self::of_bytes(&encoded))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Data supplied when recording a new audit entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEvent {
    pub actor: Actor,
    pub action: String,
    pub arg_digest: ArgumentDigest,
    pub decision: Decision,
    pub result: AuditResult,
}

/// One line stored in the audit log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEntry {
    pub time: String,
    pub actor: Actor,
    pub action: String,
    pub arg_digest: ArgumentDigest,
    pub decision: Decision,
    pub result: AuditResult,
}

/// Result of reading the audit log, including any corrupt lines skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadReport {
    pub entries: Vec<AuditEntry>,
    pub skipped_lines: usize,
}

/// Result of exporting the audit log, including any corrupt lines skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportReport {
    pub exported_lines: usize,
    pub skipped_lines: usize,
}

/// Size and retention settings for log rotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RotationConfig {
    pub max_file_bytes: u64,
    pub max_rotated_files: usize,
}

impl Default for RotationConfig {
    fn default() -> Self {
        Self {
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            max_rotated_files: DEFAULT_MAX_ROTATED_FILES,
        }
    }
}

/// Errors returned by audit log operations.
#[derive(Debug, Error)]
pub enum AuditError {
    #[error("invalid audit log path: {path}")]
    InvalidPath { path: PathBuf },
    #[error(
        "invalid rotation config: max_file_bytes={max_file_bytes}, max_rotated_files={max_rotated_files}"
    )]
    InvalidConfig {
        max_file_bytes: u64,
        max_rotated_files: usize,
    },
    #[error("only the user can clear the audit log (got {actor:?})")]
    ClearDenied { actor: Actor },
    #[error("audit log lock is poisoned")]
    LockPoisoned,
    #[error("failed to serialize {context}: {source}")]
    Serialize {
        context: &'static str,
        #[source]
        source: serde_json::Error,
    },
    #[error("audit log I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// Append-only JSON-lines audit log.
///
/// Intentionally not `Clone`; share one instance through `Arc<AuditLog>`.
#[derive(Debug)]
pub struct AuditLog {
    path: PathBuf,
    rotation: RotationConfig,
    lock: Mutex<()>,
}

impl AuditLog {
    pub fn open(path: impl Into<PathBuf>, rotation: RotationConfig) -> Result<Self, AuditError> {
        let path = path.into();
        if path.file_name().is_none() {
            return Err(AuditError::InvalidPath { path });
        }
        if rotation.max_file_bytes == 0 || rotation.max_rotated_files == 0 {
            return Err(AuditError::InvalidConfig {
                max_file_bytes: rotation.max_file_bytes,
                max_rotated_files: rotation.max_rotated_files,
            });
        }
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|source| AuditError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        Ok(Self {
            path,
            rotation,
            lock: Mutex::new(()),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Checks that the active log file can be opened for appending.
    pub(crate) fn ensure_writable(&self) -> Result<(), AuditError> {
        let _guard = self.lock.lock().map_err(|_| AuditError::LockPoisoned)?;
        let _file = open_append_file(&self.path)?;
        Ok(())
    }

    /// Appends an entry with the current UTC time, rotating by size when needed.
    pub fn record(&self, event: AuditEvent) -> Result<AuditEntry, AuditError> {
        let _guard = self.lock.lock().map_err(|_| AuditError::LockPoisoned)?;
        let entry = AuditEntry {
            time: utc_now_rfc3339(),
            actor: event.actor,
            action: event.action,
            arg_digest: event.arg_digest,
            decision: event.decision,
            result: event.result,
        };
        let line = format_entry_line(&entry)?;
        let current_size = file_len_or_zero(&self.path)?;
        let leading_nl = current_size > 0 && needs_leading_newline(&self.path)?;
        let extra = line.len() as u64 + u64::from(leading_nl);
        let write_leading_nl = if current_size > 0
            && current_size.saturating_add(extra) > self.rotation.max_file_bytes
        {
            rotate_files(&self.path, self.rotation.max_rotated_files)?;
            false
        } else {
            leading_nl
        };
        let payload = if write_leading_nl {
            format!("\n{line}")
        } else {
            line
        };
        append_bytes(&self.path, payload.as_bytes())?;
        Ok(entry)
    }

    /// Reads all valid entries across rotated files and the active log in chronological order.
    pub fn read_all(&self) -> Result<ReadReport, AuditError> {
        let _guard = self.lock.lock().map_err(|_| AuditError::LockPoisoned)?;
        let mut entries = Vec::new();
        let mut skipped_lines = 0usize;
        for file_path in log_files_oldest_first(&self.path)? {
            skipped_lines += read_entries_from(&file_path, &mut entries)?;
        }
        Ok(ReadReport {
            entries,
            skipped_lines,
        })
    }

    /// Exports all valid log lines in chronological order to `dest`.
    ///
    /// Bad or partial lines are skipped and counted in `ExportReport`.
    pub fn export(&self, dest: &Path) -> Result<ExportReport, AuditError> {
        let _guard = self.lock.lock().map_err(|_| AuditError::LockPoisoned)?;
        let mut out = Vec::new();
        let mut exported_lines = 0usize;
        let mut skipped_lines = 0usize;
        for file_path in log_files_oldest_first(&self.path)? {
            let (exported, skipped) = append_valid_lines(&file_path, &mut out)?;
            exported_lines += exported;
            skipped_lines += skipped;
        }
        write_atomic(dest, &out, FileModePolicy::PreserveOrDefault).map_err(|source| {
            AuditError::Io {
                path: dest.to_path_buf(),
                source,
            }
        })?;
        Ok(ExportReport {
            exported_lines,
            skipped_lines,
        })
    }

    /// Clears the audit log. Only `Actor::User` is allowed.
    ///
    /// Deletes rotated files oldest first before atomically replacing the
    /// active log with a 0600 file whose first line records the clear action.
    pub fn clear(&self, actor: Actor) -> Result<AuditEntry, AuditError> {
        if actor != Actor::User {
            return Err(AuditError::ClearDenied { actor });
        }
        let _guard = self.lock.lock().map_err(|_| AuditError::LockPoisoned)?;
        for (_, rotated) in existing_rotated_files(&self.path)? {
            fs::remove_file(&rotated).map_err(|source| AuditError::Io {
                path: rotated,
                source,
            })?;
        }
        let entry = AuditEntry {
            time: utc_now_rfc3339(),
            actor: Actor::User,
            action: "audit.clear".to_string(),
            arg_digest: ArgumentDigest::of_bytes(b""),
            decision: Decision::Allow,
            result: AuditResult::Recorded,
        };
        let line = format_entry_line(&entry)?;
        write_atomic(&self.path, line.as_bytes(), FileModePolicy::Private).map_err(|source| {
            AuditError::Io {
                path: self.path.clone(),
                source,
            }
        })?;
        Ok(entry)
    }
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

fn format_entry_line(entry: &AuditEntry) -> Result<String, AuditError> {
    let mut line = serde_json::to_string(entry).map_err(|source| AuditError::Serialize {
        context: "audit entry",
        source,
    })?;
    line.push('\n');
    Ok(line)
}

fn file_len_or_zero(path: &Path) -> Result<u64, AuditError> {
    match fs::metadata(path) {
        Ok(meta) => Ok(meta.len()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(source) => Err(AuditError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

fn needs_leading_newline(path: &Path) -> Result<bool, AuditError> {
    let mut file = File::open(path).map_err(|source| AuditError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    file.seek(SeekFrom::End(-1))
        .map_err(|source| AuditError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    let mut last = [0u8; 1];
    file.read_exact(&mut last)
        .map_err(|source| AuditError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    Ok(last[0] != b'\n')
}

fn open_append_file(path: &Path) -> Result<File, AuditError> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map_err(|source| AuditError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn append_bytes(path: &Path, bytes: &[u8]) -> Result<(), AuditError> {
    let mut file = open_append_file(path)?;
    file.write_all(bytes).map_err(|source| AuditError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    file.sync_data().map_err(|source| AuditError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(())
}

fn read_entries_from(path: &Path, out: &mut Vec<AuditEntry>) -> Result<usize, AuditError> {
    let file = File::open(path).map_err(|source| AuditError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut reader = BufReader::new(file);
    let mut buf = Vec::new();
    let mut skipped = 0usize;
    loop {
        buf.clear();
        let read = reader
            .read_until(b'\n', &mut buf)
            .map_err(|source| AuditError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        if read == 0 {
            break;
        }
        let trimmed = trim_line_end(&buf);
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_slice::<AuditEntry>(trimmed) {
            Ok(entry) => out.push(entry),
            Err(_) => skipped += 1,
        }
    }
    Ok(skipped)
}

fn append_valid_lines(path: &Path, out: &mut Vec<u8>) -> Result<(usize, usize), AuditError> {
    let file = File::open(path).map_err(|source| AuditError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut reader = BufReader::new(file);
    let mut buf = Vec::new();
    let mut exported = 0usize;
    let mut skipped = 0usize;
    loop {
        buf.clear();
        let read = reader
            .read_until(b'\n', &mut buf)
            .map_err(|source| AuditError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        if read == 0 {
            break;
        }
        let trimmed = trim_line_end(&buf);
        if trimmed.is_empty() {
            continue;
        }
        if serde_json::from_slice::<AuditEntry>(trimmed).is_ok() {
            out.extend_from_slice(trimmed);
            out.push(b'\n');
            exported += 1;
        } else {
            skipped += 1;
        }
    }
    Ok((exported, skipped))
}

fn trim_line_end(line: &[u8]) -> &[u8] {
    let mut end = line.len();
    while end > 0 && matches!(line[end - 1], b'\n' | b'\r') {
        end -= 1;
    }
    &line[..end]
}

/// Formats the current system time as UTC RFC 3339 with milliseconds.
pub(crate) fn utc_now_rfc3339() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format_unix_utc(dur.as_secs(), dur.subsec_millis())
}

/// Formats a Unix timestamp in UTC as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
pub fn format_unix_utc(secs: u64, millis: u32) -> String {
    let days = (secs / 86_400) as i64;
    let secs_of_day = secs % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

// Howard Hinnant's Gregorian civil-from-days conversion for Unix epoch days.
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32)
}
