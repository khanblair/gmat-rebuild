//! Recent missions: the last ten missions the app opened, newest first. The list holds paths
//! only and lives beside the audit log in the app support folder. A broken or oversized list
//! file reads as an empty list, and a file that no longer exists is left out when the list is
//! shown.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui_kit::Context;

use crate::shell::MainWindow;

/// Most missions kept in the list.
pub const RECENT_LIMIT: usize = 10;
/// File name of the list, in the same folder as the audit log.
pub const RECENT_FILE_NAME: &str = "recent-missions.json";
/// Largest list file read. A bigger file counts as broken.
const MAX_LIST_BYTES: u64 = 16 * 1024;

/// Reads the list at `path`. A missing, linked, oversized, unreadable or malformed file gives
/// an empty list.
pub fn load_recent(path: &Path) -> Vec<PathBuf> {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Vec::new();
    };
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_LIST_BYTES {
        return Vec::new();
    }
    match fs::read_to_string(path) {
        Ok(text) => parse_recent(&text),
        Err(_) => Vec::new(),
    }
}

/// Parses the list text: a JSON array of absolute path strings. Anything else gives an empty list.
/// Duplicates and entries past the cap are dropped, keeping the order.
pub fn parse_recent(text: &str) -> Vec<PathBuf> {
    let Ok(names) = serde_json::from_str::<Vec<String>>(text) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for name in names {
        let path = PathBuf::from(name);
        if path.is_absolute() && !list.contains(&path) {
            list.push(path);
        }
        if list.len() == RECENT_LIMIT {
            break;
        }
    }
    list
}

/// Moves `path` to the front of `list`, removes any older copy and keeps at most `RECENT_LIMIT`.
pub fn push_recent(list: &mut Vec<PathBuf>, path: PathBuf) {
    list.retain(|item| item != &path);
    list.insert(0, path);
    list.truncate(RECENT_LIMIT);
}

/// The entries that still exist as files, in the same order.
pub fn visible_recent(list: &[PathBuf]) -> Vec<PathBuf> {
    visible_recent_with(list, Path::is_file)
}

/// The entries `exists` accepts, in the same order.
pub fn visible_recent_with(list: &[PathBuf], exists: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    list.iter()
        .filter(|item| exists(item.as_path()))
        .cloned()
        .collect()
}

/// Writes the list to `path` through a temporary file, so a crash cannot leave half a file.
/// Entries that are not valid UTF-8 are not stored.
pub fn save_recent(path: &Path, list: &[PathBuf]) -> Result<(), String> {
    let names: Vec<&str> = list
        .iter()
        .take(RECENT_LIMIT)
        .filter_map(|item| item.to_str())
        .collect();
    let text = serde_json::to_string_pretty(&names)
        .map_err(|err| format!("Could not write the recent missions list: {err}."))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "Could not create the recent missions folder ({}): {err}.",
                parent.display()
            )
        })?;
    }
    if let Ok(meta) = fs::symlink_metadata(path)
        && (meta.file_type().is_symlink() || !meta.is_file())
    {
        return Err(format!(
            "Recent missions list is not a plain file: {}.",
            path.display()
        ));
    }
    let temp = path.with_extension("json.tmp");
    // A leftover temp file or link is removed by its own name; remove_file does not follow a link.
    if fs::symlink_metadata(&temp).is_ok() {
        fs::remove_file(&temp).map_err(|err| {
            format!(
                "Could not clear the recent missions temp file ({}): {err}.",
                temp.display()
            )
        })?;
    }
    // create_new never opens an existing path, so nothing can be written through a link that
    // appears after the removal above.
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .and_then(|mut file| file.write_all(text.as_bytes()));
    if let Err(err) = written {
        let _ = fs::remove_file(&temp);
        return Err(format!(
            "Could not save the recent missions list ({}): {err}.",
            path.display()
        ));
    }
    fs::rename(&temp, path).map_err(|err| {
        let _ = fs::remove_file(&temp);
        format!(
            "Could not save the recent missions list ({}): {err}.",
            path.display()
        )
    })
}

/// The last request number handed out. Each save takes the next one, in the order the opens
/// happened.
static RECENT_REQUESTS: AtomicU64 = AtomicU64::new(0);
/// The request number of the list last written to each file. A save with an older number is
/// skipped, so a slow older save cannot put back an older list.
static RECENT_WRITTEN: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());

/// The number for the next save request.
pub fn next_recent_request() -> u64 {
    RECENT_REQUESTS.fetch_add(1, Ordering::SeqCst) + 1
}

/// Saves the list unless a newer request already wrote this file. The lock is held for the
/// write, so two saves to one file never interleave.
pub fn save_recent_in_order(path: &Path, list: &[PathBuf], request: u64) -> Result<(), String> {
    let mut written = RECENT_WRITTEN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if written.get(path).is_some_and(|last| *last > request) {
        return Ok(());
    }
    save_recent(path, list)?;
    written.insert(path.to_path_buf(), request);
    Ok(())
}

impl MainWindow {
    /// The list file: the audit log's folder plus `RECENT_FILE_NAME`. `None` when no runner
    /// exists or the audit path could not be found.
    fn recent_list_file(&self) -> Option<PathBuf> {
        let audit = self.runner.as_ref()?.config.audit_path.as_ref().ok()?;
        Some(audit.parent()?.join(RECENT_FILE_NAME))
    }

    /// Reads the list file into the window. Called once the runner exists.
    pub(crate) fn load_recent_missions(&mut self, cx: &mut Context<Self>) {
        self.recent_missions = self
            .recent_list_file()
            .map(|file| load_recent(&file))
            .unwrap_or_default();
        self.sync_app_menus(cx);
    }

    /// The recent missions to offer now, with missing files left out.
    pub(crate) fn recent_missions_shown(&self) -> Vec<PathBuf> {
        visible_recent(&self.recent_missions)
    }

    /// Puts an opened mission at the top of the list and saves the list off the interface thread.
    pub(crate) fn record_recent_mission(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        push_recent(&mut self.recent_missions, path);
        self.sync_app_menus(cx);
        let Some(file) = self.recent_list_file() else {
            return;
        };
        let list = self.recent_missions.clone();
        let request = next_recent_request();
        let bg = cx.background_executor().clone();
        bg.spawn(async move {
            if let Err(err) = save_recent_in_order(&file, &list, request) {
                eprintln!("{err}");
            }
        })
        .detach();
    }
}
