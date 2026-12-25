//! The locks that keep a delete away from a run that is being written.
//!
//! They are `flock` locks on folders, so the system drops one when the process that holds it
//! ends, also when it crashes. A runner holds the lock of its run folder while the run lives.
//! While it makes that folder, and while a delete works, the `runs` folder is locked too, so a
//! delete never meets a run folder that is not locked yet.

use std::fs::{File, TryLockError};
use std::io;

/// One held folder lock. Dropping it releases the folder.
#[derive(Debug)]
pub struct RunLock {
    /// The lock lasts as long as this handle is open.
    _folder: File,
}

/// Locks `folder`, and waits while another holder has it.
pub(crate) fn lock(folder: File) -> io::Result<RunLock> {
    match folder.lock() {
        Ok(()) => Ok(RunLock { _folder: folder }),
        Err(err) if has_no_locks(&err) => Ok(RunLock { _folder: folder }),
        Err(err) => Err(err),
    }
}

/// Locks `folder` only when it is free. `None` when another holder has it.
pub(crate) fn try_lock(folder: File) -> io::Result<Option<RunLock>> {
    match folder.try_lock() {
        Ok(()) => Ok(Some(RunLock { _folder: folder })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(err)) if has_no_locks(&err) => {
            Ok(Some(RunLock { _folder: folder }))
        }
        Err(TryLockError::Error(err)) => Err(err),
    }
}

/// Some network volumes have no locks. A workspace there still runs and deletes, and another
/// process is then not seen.
fn has_no_locks(err: &io::Error) -> bool {
    err.kind() == io::ErrorKind::Unsupported || err.raw_os_error() == Some(libc::ENOTSUP)
}
