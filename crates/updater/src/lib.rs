//! Checks for a new version, downloads it, verifies our signature and installs it.
//!
//! No window code lives here. The app wires these functions to its interface later.
#![forbid(unsafe_code)]

pub mod check;
pub mod curl;
pub mod download;
pub mod error;
pub mod feed;
pub mod hex;
pub mod install;
pub mod keys;
pub mod manifest;
pub mod plist;
pub mod release;
pub mod restart;
pub mod transport;

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A name part that is unique within this process run. Used for temp and staging folder names.
pub fn unique_suffix() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{}-{nanos}-{count}", std::process::id())
}
