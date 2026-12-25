//! File steps through open folder handles, shared by undo, run records and search.
//!
//! A folder path is walked one level at a time from an open handle on the
//! workspace root. Each level is opened with `O_NOFOLLOW`, so a link is an
//! error. Every file step (read, stage, remove, list, size) starts with
//! `Folder::ready`, which reopens each level by name and compares it with the
//! handle held for it. A level that became a link, or another folder, gives
//! `HandleError::SymbolicLink` or `HandleError::Changed`. The file step itself
//! always goes through the held handle, so nothing outside the workspace is
//! read or written.
//!
//! Known limit: the check compares names, so a folder that is moved (not
//! linked) away between the check and the file step is still written to,
//! through the handle, wherever it now sits inside the workspace. The owner
//! accepted this risk in `docs/security.md` (workspace boundary).

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rustix::fs::{
    AtFlags, Dir, FileType, Mode, OFlags, Stat, fchmod, fstat, mkdirat, open, openat, renameat,
    statat, unlinkat,
};

use crate::atomic_write::FileModePolicy;

/// Errors from a file step through a folder handle.
#[derive(Debug)]
pub(crate) enum HandleError {
    /// A folder on the path, or the file, is a symbolic link.
    SymbolicLink,
    /// A folder on the path was replaced after it was opened.
    Changed,
    /// The name is missing.
    NotFound,
    /// The name already exists (used when making a folder).
    Exists,
    /// The entry is not a regular file.
    NotRegular,
    /// Some other I/O failure.
    Io(io::Error),
}

/// Open handle on a real folder. Opened once per operation.
pub(crate) struct Root {
    fd: OwnedFd,
}

/// One opened folder level below a root.
struct Level {
    name: OsString,
    fd: OwnedFd,
    stat: Stat,
}

/// A verified chain of folders below a [`Root`]. The last level is the folder
/// that file steps act on. With no levels, the folder is the root itself.
pub(crate) struct Folder<'r> {
    root: &'r Root,
    levels: Vec<Level>,
}

/// A written, synced temporary file waiting for [`Staged::commit`].
/// Dropping it without a commit removes the temporary file.
pub(crate) struct Staged {
    dir: OwnedFd,
    target: OsString,
    temp: OsString,
    committed: bool,
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

impl Root {
    /// Opens `path` as a folder handle. The path must already be a real folder.
    pub(crate) fn open(path: &Path) -> Result<Self, HandleError> {
        let fd = sys(open(path, dir_flags(), Mode::empty())).map_err(classify)?;
        Ok(Self { fd })
    }

    /// Opens the folder at `parts` below this root, one level at a time.
    /// Missing folders are made when `create` is true.
    pub(crate) fn folder(
        &self,
        parts: &[OsString],
        create: bool,
    ) -> Result<Folder<'_>, HandleError> {
        let mut levels: Vec<Level> = Vec::with_capacity(parts.len());
        for part in parts {
            let fd = {
                let parent = match levels.last() {
                    Some(level) => level.fd.as_fd(),
                    None => self.fd.as_fd(),
                };
                open_level(parent, part, create)?
            };
            let stat = sys(fstat(&fd)).map_err(classify)?;
            levels.push(Level {
                name: part.clone(),
                fd,
                stat,
            });
        }
        Ok(Folder { root: self, levels })
    }
}

impl Folder<'_> {
    /// The handle of the folder that file steps act on.
    fn fd(&self) -> BorrowedFd<'_> {
        match self.levels.last() {
            Some(level) => level.fd.as_fd(),
            None => self.root.fd.as_fd(),
        }
    }

    /// Checks that no level was replaced since it was opened. Runs before every file step.
    pub(crate) fn ready(&self) -> Result<(), HandleError> {
        #[cfg(test)]
        run_test_hook();
        self.verify()
    }

    /// Reads a regular file, up to `max` bytes. `None` when the name is missing.
    pub(crate) fn read(&self, name: &OsStr, max: u64) -> Result<Option<Vec<u8>>, HandleError> {
        self.ready()?;
        let fd = match sys(openat(self.fd(), name, file_flags(), Mode::empty())) {
            Ok(fd) => fd,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(classify(err)),
        };
        let stat = sys(fstat(&fd)).map_err(classify)?;
        if !FileType::from_raw_mode(stat.st_mode).is_file() {
            return Err(HandleError::NotRegular);
        }
        let mut file = File::from(fd);
        let mut bytes = Vec::new();
        Read::take(&mut file, max)
            .read_to_end(&mut bytes)
            .map_err(HandleError::Io)?;
        Ok(Some(bytes))
    }

    /// Writes `bytes` to a temporary file in this folder. Call [`Staged::commit`] to rename it over `name`.
    pub(crate) fn stage(
        &self,
        name: &OsStr,
        bytes: &[u8],
        policy: FileModePolicy,
    ) -> Result<Staged, HandleError> {
        self.ready()?;
        let existing = match sys(statat(self.fd(), name, AtFlags::SYMLINK_NOFOLLOW)) {
            Ok(stat) if FileType::from_raw_mode(stat.st_mode).is_file() => {
                Some(stat.st_mode & 0o7777)
            }
            Ok(_) => None,
            Err(err) if err.kind() == io::ErrorKind::NotFound => None,
            Err(err) => return Err(classify(err)),
        };
        // Replacing a file: create as 0600, then copy the old mode. New file: default mode.
        let (create_mode, restore) = match (policy, existing) {
            (FileModePolicy::Private, _) => (0o600, None),
            (FileModePolicy::PreserveOrDefault, Some(bits)) => (0o600, Some(bits)),
            (FileModePolicy::PreserveOrDefault, None) => (0o666, None),
        };
        // The clone is made before the file exists, so a failed clone leaves nothing behind.
        let dir = self.fd().try_clone_to_owned().map_err(HandleError::Io)?;
        let temp = temp_name();
        let fd = sys(openat(
            self.fd(),
            temp.as_os_str(),
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_raw_mode(create_mode),
        ))
        .map_err(classify)?;
        // Dropped on any error below, which removes the temporary file.
        let staged = Staged {
            dir,
            target: name.to_os_string(),
            temp,
            committed: false,
        };
        let mut file = File::from(fd);
        file.write_all(bytes).map_err(HandleError::Io)?;
        if let Some(bits) = restore {
            sys(fchmod(&file, Mode::from_raw_mode(bits))).map_err(HandleError::Io)?;
        }
        file.sync_all().map_err(HandleError::Io)?;
        Ok(staged)
    }

    /// Stages a file, checks the folder again, then renames it into place. A
    /// folder swapped between the stage and the rename gives an error and no commit.
    pub(crate) fn write_checked(
        &self,
        name: &OsStr,
        bytes: &[u8],
        policy: FileModePolicy,
    ) -> Result<(), HandleError> {
        let staged = self.stage(name, bytes, policy)?;
        self.ready()?;
        staged.commit()
    }

    /// Makes one folder directly inside this folder. Fails with `Exists` if the name is taken.
    pub(crate) fn make_dir(&self, name: &OsStr) -> Result<(), HandleError> {
        self.ready()?;
        match sys(mkdirat(self.fd(), name, Mode::from_raw_mode(0o755))) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => Err(HandleError::Exists),
            Err(err) => Err(classify(err)),
        }
    }

    /// Size in bytes of an entry, without following a link.
    pub(crate) fn file_len(&self, name: &OsStr) -> Result<u64, HandleError> {
        self.ready()?;
        let stat = sys(statat(self.fd(), name, AtFlags::SYMLINK_NOFOLLOW)).map_err(classify)?;
        Ok(u64::try_from(stat.st_size).unwrap_or(u64::MAX))
    }

    /// Removes a file. A missing name is not an error.
    pub(crate) fn remove(&self, name: &OsStr) -> Result<(), HandleError> {
        self.ready()?;
        match sys(unlinkat(self.fd(), name, AtFlags::empty())) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(classify(err)),
        }
    }

    /// Removes an empty folder directly inside this folder. A missing name is not an error.
    /// A link is refused, so nothing outside the folder is removed.
    pub(crate) fn remove_dir(&self, name: &OsStr) -> Result<(), HandleError> {
        self.ready()?;
        match sys(unlinkat(self.fd(), name, AtFlags::REMOVEDIR)) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(classify(err)),
        }
    }

    /// Opens this folder again, as a handle of its own that can be locked.
    pub(crate) fn reopen(&self) -> Result<File, HandleError> {
        self.open_dir(OsStr::new("."))
    }

    /// Opens the folder `name` directly inside this one, as a handle that can be locked. A
    /// link is refused.
    pub(crate) fn open_dir(&self, name: &OsStr) -> Result<File, HandleError> {
        self.ready()?;
        open_level(self.fd(), name, false).map(File::from)
    }

    /// Lists the entries of this folder, without following links.
    pub(crate) fn list(&self) -> Result<Vec<(OsString, FileType)>, HandleError> {
        self.ready()?;
        let dir = sys(Dir::read_from(self.fd())).map_err(classify)?;
        let mut entries = Vec::new();
        for entry in dir {
            let entry = sys(entry).map_err(classify)?;
            let raw = entry.file_name().to_bytes();
            if raw == b"." || raw == b".." {
                continue;
            }
            let name = OsStr::from_bytes(raw).to_os_string();
            let mut kind = entry.file_type();
            if matches!(kind, FileType::Unknown) {
                kind = sys(statat(
                    self.fd(),
                    name.as_os_str(),
                    AtFlags::SYMLINK_NOFOLLOW,
                ))
                .map(|stat| FileType::from_raw_mode(stat.st_mode))
                .map_err(classify)?;
            }
            entries.push((name, kind));
        }
        Ok(entries)
    }

    /// Reopens every level by name and compares it with the held handle.
    fn verify(&self) -> Result<(), HandleError> {
        for (index, level) in self.levels.iter().enumerate() {
            let parent = if index == 0 {
                self.root.fd.as_fd()
            } else {
                self.levels[index - 1].fd.as_fd()
            };
            let fd = match sys(openat(
                parent,
                level.name.as_os_str(),
                dir_flags(),
                Mode::empty(),
            )) {
                Ok(fd) => fd,
                Err(err) => {
                    return Err(match classify(err) {
                        HandleError::NotFound
                        | HandleError::Changed
                        | HandleError::SymbolicLink => replaced(parent, &level.name),
                        other => other,
                    });
                }
            };
            let now = sys(fstat(&fd)).map_err(classify)?;
            if now.st_dev != level.stat.st_dev || now.st_ino != level.stat.st_ino {
                return Err(HandleError::Changed);
            }
        }
        Ok(())
    }
}

impl Staged {
    /// Renames the temporary file over the target name in the same folder.
    pub(crate) fn commit(mut self) -> Result<(), HandleError> {
        sys(renameat(
            &self.dir,
            self.temp.as_os_str(),
            &self.dir,
            self.target.as_os_str(),
        ))
        .map_err(classify)?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.committed {
            let _ = unlinkat(&self.dir, self.temp.as_os_str(), AtFlags::empty());
        }
    }
}

/// The normal parts of a path, dropping `.`, `..` and the root. Callers check the path first.
pub(crate) fn normal_parts(path: &Path) -> Vec<OsString> {
    path.components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name.to_os_string()),
            _ => None,
        })
        .collect()
}

/// Converts a rustix result to a std I/O result, so `ErrorKind` checks work.
fn sys<T>(result: rustix::io::Result<T>) -> io::Result<T> {
    result.map_err(io::Error::from)
}

fn open_level(parent: BorrowedFd<'_>, name: &OsStr, create: bool) -> Result<OwnedFd, HandleError> {
    match sys(openat(parent, name, dir_flags(), Mode::empty())) {
        Ok(fd) => Ok(fd),
        Err(err) if create && err.kind() == io::ErrorKind::NotFound => {
            match sys(mkdirat(parent, name, Mode::from_raw_mode(0o755))) {
                Ok(()) => {}
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
                Err(err) => return Err(classify(err)),
            }
            sys(openat(parent, name, dir_flags(), Mode::empty())).map_err(classify)
        }
        Err(err) => Err(match classify(err) {
            HandleError::Changed => replaced(parent, name),
            other => other,
        }),
    }
}

/// Why a level that could not be opened as a folder is refused. A link gives
/// `SymbolicLink`. macOS reports a link as `ENOTDIR` when `O_DIRECTORY` is set,
/// so the entry is looked up without following it.
fn replaced(parent: BorrowedFd<'_>, name: &OsStr) -> HandleError {
    match sys(statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)) {
        Ok(stat) if FileType::from_raw_mode(stat.st_mode).is_symlink() => HandleError::SymbolicLink,
        _ => HandleError::Changed,
    }
}

fn dir_flags() -> OFlags {
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC
}

fn file_flags() -> OFlags {
    OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC
}

fn classify(err: io::Error) -> HandleError {
    match err.raw_os_error() {
        Some(libc::ELOOP) => HandleError::SymbolicLink,
        Some(libc::ENOTDIR) => HandleError::Changed,
        _ if err.kind() == io::ErrorKind::NotFound => HandleError::NotFound,
        _ => HandleError::Io(err),
    }
}

fn temp_name() -> OsString {
    let count = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    OsString::from(format!(".gmat-tmp-{}-{nanos}-{count}", std::process::id()))
}

#[cfg(test)]
thread_local! {
    static BEFORE_FILE_STEP: std::cell::RefCell<std::collections::VecDeque<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
}

/// Queues a hook for the next check. Each check (`ready`) runs one queued hook, in
/// order, just before it verifies the folders. Tests only.
#[cfg(test)]
pub(crate) fn set_before_file_step(hook: impl FnOnce() + 'static) {
    BEFORE_FILE_STEP.with(|queue| queue.borrow_mut().push_back(Box::new(hook)));
}

#[cfg(test)]
fn run_test_hook() {
    let hook = BEFORE_FILE_STEP.with(|queue| queue.borrow_mut().pop_front());
    if let Some(hook) = hook {
        hook();
    }
}

#[cfg(test)]
#[path = "dir_handle_tests.rs"]
mod tests;
