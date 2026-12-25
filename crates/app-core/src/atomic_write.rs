//! Atomic file writes through a sibling temporary file and rename.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Permission policy for atomic file writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileModePolicy {
    /// When replacing a file, create the temporary file as 0600, then restore
    /// the original permissions before rename. New files keep default mode.
    PreserveOrDefault,
    /// Create the file as 0600 on Unix whether new or replacing an existing file.
    Private,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TempMode {
    Default,
    Private,
}

/// Writes `bytes` to `target` as a private file (0600), through a temporary file beside it that
/// is renamed over it. A failure leaves the old file in place.
pub fn write_private_file(target: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomic(target, bytes, FileModePolicy::Private)
}

/// A written and synced temporary file ready to be renamed over `target`.
///
/// If dropped without calling `commit`, the temporary file is removed.
pub(crate) struct StagedWrite {
    temp_path: PathBuf,
    target: PathBuf,
    committed: bool,
}

impl StagedWrite {
    pub(crate) fn stage(target: &Path, bytes: &[u8], policy: FileModePolicy) -> io::Result<Self> {
        let parent = match target.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };
        fs::create_dir_all(parent)?;

        let existing_perms = match policy {
            FileModePolicy::PreserveOrDefault => {
                fs::metadata(target).ok().map(|meta| meta.permissions())
            }
            FileModePolicy::Private => None,
        };
        let temp_mode = match policy {
            FileModePolicy::Private => TempMode::Private,
            FileModePolicy::PreserveOrDefault if existing_perms.is_some() => TempMode::Private,
            FileModePolicy::PreserveOrDefault => TempMode::Default,
        };

        let temp_path = create_temp_path(parent);
        let mut file = open_temp_file(&temp_path, temp_mode)?;
        let staged = Self {
            temp_path,
            target: target.to_path_buf(),
            committed: false,
        };

        file.write_all(bytes)?;
        if let Some(perms) = existing_perms {
            file.set_permissions(perms)?;
        }
        file.sync_all()?;
        Ok(staged)
    }

    pub(crate) fn commit(mut self) -> io::Result<()> {
        fs::rename(&self.temp_path, &self.target)?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for StagedWrite {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.temp_path);
        }
    }
}

/// Writes `bytes` atomically to `path` using the given permission policy.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8], policy: FileModePolicy) -> io::Result<()> {
    StagedWrite::stage(path, bytes, policy)?.commit()
}

fn open_temp_file(path: &Path, mode: TempMode) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if mode == TempMode::Private {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = mode;
    options.open(path)
}

fn create_temp_path(parent: &Path) -> PathBuf {
    let count = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id();
    parent.join(format!(".gmat-tmp-{pid}-{nanos}-{count}"))
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn temp_file_is_created_0600_when_private_and_default_otherwise() {
        let dir =
            std::env::temp_dir().join(format!("gmat-rebuild-atomic-test-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("create test dir");

        let private_path = create_temp_path(&dir);
        let default_path = create_temp_path(&dir);
        let plain_path = create_temp_path(&dir);

        let _f1 = open_temp_file(&private_path, TempMode::Private).expect("open private temp");
        let _f2 = open_temp_file(&default_path, TempMode::Default).expect("open default temp");
        let _f3 = File::create(&plain_path).expect("open plain file");

        let private_mode = fs::metadata(&private_path).unwrap().permissions().mode() & 0o777;
        let default_mode = fs::metadata(&default_path).unwrap().permissions().mode() & 0o777;
        let plain_mode = fs::metadata(&plain_path).unwrap().permissions().mode() & 0o777;

        let _ = fs::remove_dir_all(&dir);

        assert_eq!(private_mode, 0o600);
        assert_eq!(default_mode, plain_mode);
    }
}
