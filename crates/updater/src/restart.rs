use std::path::Path;
use std::process::{Command, Stdio};

use crate::error::UpdateError;
use crate::install::is_app_folder;

pub const OPEN_PATH: &str = "/usr/bin/open";

/// Starts a new instance of the bundle with `open -n`. The caller then quits the old one.
pub fn restart(bundle: &Path) -> Result<(), UpdateError> {
    if !is_app_folder(bundle) {
        return Err(UpdateError::NotAppBundle);
    }
    let status = Command::new(OPEN_PATH)
        .arg("-n")
        .arg(bundle)
        .stdin(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(UpdateError::Restart(format!("open exited with {status}")))
    }
}
