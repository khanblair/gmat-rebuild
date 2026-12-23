//! The workspace folder: the rules for choosing it, the bounded file listing, and the path that
//! a listed file takes when it opens as a mission. No interface code here, so the rules can be
//! tested on their own. The walk runs on the background executor.

use std::fs;
use std::path::{Component, Path, PathBuf};

use app_core::actions::check_workspace_root;

use crate::run_config::{ResolvedMission, resolve_mission_path};
use crate::run_controller::RunController;

/// Folder levels below the workspace folder that the listing reads. The folder itself is level 0.
pub const MAX_DEPTH: usize = 3;
/// Most files the listing keeps. Further files are left out and the listing says so.
pub const MAX_FILES: usize = 500;
/// Most directory entries the listing reads before it stops and says so.
pub const MAX_ENTRIES: usize = 20_000;

/// Message for a `.py` file chosen when no mission is open.
pub const PYTHON_NO_MISSION_NOTICE: &str =
    "Open a mission first. A Python file opens in the Script tab beside it.";

/// Message for a `.py` file outside the open mission's workspace folder, or one that cannot be found.
pub const PYTHON_OUTSIDE_NOTICE: &str =
    "This Python file is not inside the open mission's workspace folder, so it cannot open.";

/// Message for a `.script` or `.gmf` file to edit that is outside the mission's workspace folder.
pub const TAB_OUTSIDE_NOTICE: &str =
    "This file is not inside the open mission's workspace folder, so it cannot open.";

/// Message for a listed file that is a link. Links are not opened from the Files list.
pub const LINK_NOTICE: &str = "This file is a link. Links cannot open from the Files list.";

/// The files the listing shows: mission scripts, GMF files and Python files.
pub fn is_listed_name(name: &str) -> bool {
    has_extension(name, &["script", "gmf", "py"])
}

/// True for a `.script` or `.gmf` file, which the script actions can open.
pub fn opens_in_script_tab(name: &str) -> bool {
    has_extension(name, &["script", "gmf"])
}

/// True for a `.py` file. It opens only in the Script tab, never as a mission.
pub fn is_python_name(name: &str) -> bool {
    has_extension(name, &["py"])
}

/// The `/`-separated path of a `.py` file under `workspace`, or `None` when the file is outside
/// it or is not a `.py` file. Both paths must be canonical.
pub fn python_relative_path(workspace: &Path, file: &Path) -> Option<String> {
    relative_to_root(workspace, file).filter(|rel| is_python_name(rel))
}

/// The `/`-separated path of a `.script` or `.gmf` file inside the workspace folder. Other
/// extensions are not checked here: the caller only passes files the Files list offers.
pub fn script_relative_path(workspace: &Path, file: &Path) -> Option<String> {
    relative_to_root(workspace, file)
}

/// True for a `.gmf` file. Such a mission opens, but Run is off for it.
pub fn is_gmf(name: &str) -> bool {
    has_extension(name, &["gmf"])
}

fn has_extension(name: &str, allowed: &[&str]) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| allowed.iter().any(|want| ext.eq_ignore_ascii_case(want)))
}

/// Names that are never listed: hidden entries, which covers `.gmat-rebuild`.
fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

/// The files found under a folder, as `/`-separated paths relative to it, sorted.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileListing {
    pub files: Vec<String>,
    /// True when the walk hit `MAX_FILES` or `MAX_ENTRIES` and left files out.
    pub truncated: bool,
}

/// Lists the listed files under `root`, down to `max_depth` folder levels (0 means the folder
/// itself only). Links are not followed, hidden entries are skipped, and a folder that cannot
/// be read below the top level is skipped. A top-level read failure is an error.
pub fn list_workspace_files(root: &Path, max_depth: usize) -> Result<FileListing, String> {
    fs::read_dir(root)
        .map_err(|err| format!("Could not read the folder {}: {err}.", root.display()))?;
    let mut walk = Walk {
        max_depth,
        listing: FileListing::default(),
        pending: vec![(root.to_path_buf(), String::new(), 0)],
        visited: 0,
    };
    while let Some((dir, prefix, depth)) = walk.pending.pop() {
        // A queued folder may have become a link since it was queued, so check it again first.
        if depth > 0 && !is_real_folder(&dir) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            walk.visited += 1;
            if walk.visited > MAX_ENTRIES {
                walk.listing.truncated = true;
            }
            if walk.listing.truncated {
                break;
            }
            walk.visit(&entry, &prefix, depth);
        }
        if walk.listing.truncated {
            break;
        }
    }
    walk.listing.files.sort_unstable();
    Ok(walk.listing)
}

/// True when `path` is a folder and not a link. Uses the link's own metadata, so a link is never
/// followed.
fn is_real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_dir())
}

/// The state of one listing walk: folders still to read, and the files found so far.
struct Walk {
    max_depth: usize,
    listing: FileListing,
    /// Folders to read: path, relative prefix and depth.
    pending: Vec<(PathBuf, String, usize)>,
    visited: usize,
}

impl Walk {
    /// Handles one directory entry found in the folder at `depth`, under `prefix`.
    fn visit(&mut self, entry: &fs::DirEntry, prefix: &str, depth: usize) {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            return;
        };
        // `DirEntry::file_type` does not follow links, so a link is neither a file nor a folder.
        let Ok(kind) = entry.file_type() else {
            return;
        };
        if kind.is_symlink() || is_hidden(&name) {
            return;
        }
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if kind.is_dir() {
            if depth < self.max_depth {
                self.pending.push((entry.path(), rel, depth + 1));
            }
            return;
        }
        if !kind.is_file() || !is_listed_name(&name) {
            return;
        }
        if self.listing.files.len() >= MAX_FILES {
            self.listing.truncated = true;
            return;
        }
        self.listing.files.push(rel);
    }
}

/// Checks a folder for use as the workspace. The rule is the same as for a run or an undo: not
/// `/`, not the home folder, and not a folder above it. `folder` must be canonical.
pub fn check_workspace_folder(folder: &Path, home: Option<&Path>) -> Result<(), String> {
    check_workspace_root(folder, home).map_err(|_| {
        format!(
            "Cannot open {} as the workspace: choose a folder inside your home folder, such as Documents. The home folder and the folders above it are not allowed.",
            folder.display()
        )
    })
}

/// The `/`-separated path of `file` under `root`, or `None` when `file` is not inside `root`,
/// is `root` itself, or has a part that is not a plain name. Both paths must be canonical.
pub fn relative_to_root(root: &Path, file: &Path) -> Option<String> {
    let rel = file.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for part in rel.components() {
        match part {
            Component::Normal(name) => parts.push(name.to_str()?),
            _ => return None,
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}

/// What to open: the file, and the workspace folder when one was opened. Without a folder the
/// file's own folder is the workspace, as before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTarget {
    pub path: PathBuf,
    pub root: Option<PathBuf>,
}

/// Resolves a mission for opening. A file inside the workspace folder keeps that folder as its
/// workspace, with a nested relative path. A file outside the folder by name uses its own folder,
/// as before. A path under the folder that resolves outside it (a link) is refused.
pub fn resolve_open_target(target: &OpenTarget) -> Result<ResolvedMission, String> {
    let mission = resolve_mission_path(&target.path)?;
    let Some(root) = target.root.as_deref() else {
        return Ok(mission);
    };
    let file = mission.workspace.join(&mission.relative_path);
    match relative_to_root(root, &file) {
        Some(relative_path) => Ok(ResolvedMission {
            workspace: root.to_path_buf(),
            relative_path,
            display_name: mission.display_name,
        }),
        None if target.path.starts_with(root) => Err(format!(
            "{} leads outside the workspace folder {}, so it cannot open.",
            target.path.display(),
            root.display()
        )),
        None => Ok(mission),
    }
}

/// Message for a Run control on a `.gmf` mission, or `None` when the mission may run.
pub fn non_runnable_reason(relative_path: Option<&str>) -> Option<String> {
    relative_path
        .filter(|path| is_gmf(path))
        .map(|_| "Run is off for .gmf files. Open a .script file to run it.".to_owned())
}

impl RunController {
    /// Why Run is off for the open mission, if it is a `.gmf` file.
    pub(crate) fn non_runnable_reason(&self) -> Option<String> {
        non_runnable_reason(self.mission_relative_path())
    }
}
