//! Background reads, writes and file stamps for the script pane. Everything here runs off the
//! interface thread and goes through the script actions as the user, except the cheap
//! file stamp, which only reads the file's modified time and size.

use std::path::Path;
use std::time::SystemTime;

use app_core::actions::{ActionOutput, ActionSession};
use serde_json::json;

/// Lines asked for per `script.read` call. The action caps a call at its own limit too.
const PAGE_LINES: usize = 2000;

/// The script text as the file holds it, with the digest the action reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LoadedText {
    pub(crate) text: String,
    pub(crate) digest: String,
}

/// Modified time and size of the mission file. A change in either means "read it again".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

/// Reads the file's stamp. `None` when the file cannot be read (for example, it is gone).
pub(crate) fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(FileStamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

/// Reads the whole script with `script.read`, page by page, as the user.
/// A digest that changes between pages means the file changed while reading.
pub(crate) fn read_script(session: &ActionSession, path: &str) -> Result<LoadedText, String> {
    let mut text = String::new();
    let mut first_line = 1usize;
    let mut digest: Option<String> = None;
    loop {
        let args = json!({
            "path": path,
            "first_line": first_line,
            "line_count": PAGE_LINES,
        });
        let output = session
            .run_as_user("script.read", args)
            .map_err(|err| err.to_string())?;
        let ActionOutput::ScriptRead {
            text: page,
            line_count,
            truncated,
            digest: page_digest,
            ..
        } = output
        else {
            return Err("The script could not be read: unexpected reply.".to_string());
        };
        match &digest {
            Some(first) if *first != page_digest => {
                return Err("The script changed while it was being read. Try again.".to_string());
            }
            Some(_) => {}
            None => digest = Some(page_digest),
        }
        text.push_str(&page);
        if !truncated {
            break;
        }
        if line_count == 0 {
            return Err("The script could not be read to its end.".to_string());
        }
        first_line += line_count;
    }
    Ok(LoadedText {
        text,
        digest: digest.unwrap_or_default(),
    })
}

/// Result of one save attempt, sent back from the background thread.
pub(crate) enum SaveOutcome {
    Saved {
        text: String,
        digest: String,
        recovery_warning: Option<String>,
    },
    /// The file no longer matches what the pane last read or wrote.
    Changed {
        disk: String,
        digest: String,
    },
    Failed(String),
}

/// Runs on the background thread. Writes the editor text over the file's last known text.
pub(crate) fn run_save(
    session: &ActionSession,
    path: &str,
    old_text: String,
    text: String,
) -> SaveOutcome {
    let args = json!({
        "path": path,
        "old_text": old_text.clone(),
        "new_text": text.clone(),
    });
    match session.run_as_user("script.edit", args) {
        Ok(ActionOutput::ScriptEdit { after_digest, .. }) => SaveOutcome::Saved {
            text,
            digest: after_digest,
            recovery_warning: None,
        },
        Ok(_) => SaveOutcome::Failed("The save returned an unexpected reply.".to_string()),
        Err(err) => match read_script(session, path) {
            Ok(disk) if disk.text != old_text => SaveOutcome::Changed {
                disk: disk.text,
                digest: disk.digest,
            },
            Ok(_) => SaveOutcome::Failed(err.to_string()),
            Err(read_err) => SaveOutcome::Failed(read_err),
        },
    }
}
