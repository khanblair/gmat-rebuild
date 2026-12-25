//! Copies a mission, and the files it and the new values name, into a folder at their
//! workspace paths, so the engine can load an edited copy. Only files inside the workspace are copied, a link that
//! leads out of it is not followed, and hidden files and folders are never read.

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};

use super::FieldEdit;
use crate::action_fs::{read_mission_text, validate_mission_path};
use crate::script_facts::MAX_INCLUDE_FILES;

/// Largest single file copied, and the most copied for one check.
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
// macOS O_NOFOLLOW. A path swapped for a link after it was checked is not read.
const NO_FOLLOW: i32 = 0x100;

pub(super) struct Staged {
    /// The mission's path inside the workspace and inside the stage.
    pub(super) relative: String,
    pub(super) text: String,
    /// Files that are named and exist but were not copied.
    pub(super) left_out: Vec<String>,
    /// The fields whose new value names one of those files, so the engine cannot judge them.
    pub(super) unstaged_fields: BTreeSet<String>,
}

/// A file or folder that a script line names.
struct Named {
    name: String,
    include: bool,
    function: bool,
}

struct Walk<'a> {
    root: PathBuf,
    stage: &'a Path,
    seen: BTreeSet<String>,
    left_out: BTreeSet<String>,
    /// Counts every file left out, to tell which new value named one.
    skipped: usize,
    bytes: u64,
    /// Texts still to be read for names, each with the folder it sits in.
    queue: Vec<(String, String)>,
}

pub(super) fn stage_mission(
    workspace: &Path,
    path: &str,
    edits: &[FieldEdit],
    stage: &Path,
) -> Result<Staged, String> {
    let mission = validate_mission_path(workspace, path).map_err(|err| err.to_string())?;
    let (text, _) = read_mission_text(&mission).map_err(|err| err.to_string())?;
    copy_into(stage, &mission.relative, text.as_bytes())?;
    let mission_folder = folder_of(&mission.relative).to_owned();
    let mut walk = Walk {
        root: fs::canonicalize(workspace).map_err(|err| err.to_string())?,
        stage,
        seen: BTreeSet::from([mission.relative.clone()]),
        left_out: BTreeSet::new(),
        skipped: 0,
        bytes: 0,
        queue: vec![(mission_folder.clone(), text.clone())],
    };
    let unstaged_fields = walk.take_new_values(&mission_folder, edits)?;
    while let Some((folder, source)) = walk.queue.pop() {
        for named in named_files(&source) {
            // GMAT reads a name from the folder of the file that holds it, or of the mission.
            walk.take(&folder, &named)?;
            if folder != mission_folder {
                walk.take(&mission_folder, &named)?;
            }
        }
    }
    Ok(Staged {
        relative: mission.relative,
        text,
        left_out: walk.left_out.into_iter().collect(),
        unstaged_fields,
    })
}

impl Walk<'_> {
    /// Copies the files the new values name, and returns the fields that named one it left out.
    fn take_new_values(
        &mut self,
        folder: &str,
        edits: &[FieldEdit],
    ) -> Result<BTreeSet<String>, String> {
        let mut unstaged = BTreeSet::new();
        for edit in edits {
            let before = self.skipped;
            let line = format!("GMAT {}.{} = {}", edit.name, edit.field, edit.value);
            for named in named_files(&line) {
                self.take(folder, &named)?;
            }
            if self.skipped > before {
                unstaged.insert(edit.field.clone());
            }
        }
        Ok(unstaged)
    }

    fn leave_out(&mut self, name: String) {
        self.left_out.insert(name);
        self.skipped += 1;
    }

    /// Copies what `named` points to from `folder`, if it is there and may be copied.
    fn take(&mut self, folder: &str, named: &Named) -> Result<(), String> {
        let name = Path::new(&named.name);
        let joined = Path::new(folder).join(name);
        let Some(relative) = (!name.is_absolute()).then(|| inside(&joined)).flatten() else {
            if self.root.join(&joined).is_file() {
                self.leave_out(named.name.clone());
            }
            return Ok(());
        };
        let full = self.root.join(&relative);
        let Ok(real) = fs::canonicalize(&full) else {
            return Ok(());
        };
        let allowed = !hidden(Path::new(&relative))
            && real
                .strip_prefix(&self.root)
                .is_ok_and(|real| !hidden(real));
        if !allowed {
            self.leave_out(named.name.clone());
            return Ok(());
        }
        if real.is_dir() {
            return if named.function {
                self.take_functions(&relative, &real)
            } else {
                Ok(())
            };
        }
        self.take_file(relative, &real, named)
    }

    fn take_file(&mut self, relative: String, real: &Path, named: &Named) -> Result<(), String> {
        let Ok(meta) = fs::metadata(real) else {
            return Ok(());
        };
        if !meta.is_file() || !self.seen.insert(relative.clone()) {
            return Ok(());
        }
        let too_many = self.seen.len() > MAX_INCLUDE_FILES;
        if too_many || meta.len() > MAX_FILE_BYTES || self.bytes + meta.len() > MAX_TOTAL_BYTES {
            self.leave_out(relative);
            return Ok(());
        }
        let mut bytes = Vec::new();
        let read = OpenOptions::new()
            .read(true)
            .custom_flags(NO_FOLLOW)
            .open(real)
            .and_then(|file| file.take(MAX_FILE_BYTES).read_to_end(&mut bytes));
        if read.is_err() {
            self.leave_out(relative);
            return Ok(());
        }
        self.bytes += bytes.len() as u64;
        copy_into(self.stage, &relative, &bytes)?;
        let script = relative.ends_with(".script") || relative.ends_with(".gmf");
        if (named.include || script)
            && let Ok(text) = String::from_utf8(bytes)
        {
            self.queue.push((folder_of(&relative).to_owned(), text));
        }
        Ok(())
    }

    /// A function path may name a folder, which holds the function files.
    fn take_functions(&mut self, relative: &str, real: &Path) -> Result<(), String> {
        let entries = fs::read_dir(real).map_err(|err| err.to_string())?;
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.ends_with(".gmf"))
            .collect();
        names.sort();
        for name in names {
            let named = Named {
                name,
                include: false,
                function: false,
            };
            self.take(relative, &named)?;
        }
        Ok(())
    }
}

fn folder_of(relative: &str) -> &str {
    relative.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// `path` with its `.` and `..` parts worked out, or `None` when it climbs out of the folder it
/// starts in.
fn inside(path: &Path) -> Option<String> {
    let mut kept = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => kept.push(name),
            Component::CurDir => {}
            Component::ParentDir if kept.pop() => {}
            _ => return None,
        }
    }
    kept.to_str()
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn hidden(path: &Path) -> bool {
    path.components()
        .any(|part| part.as_os_str().to_string_lossy().starts_with('.'))
}

/// The quoted texts and the plain words that could name a file, outside comments.
fn named_files(text: &str) -> Vec<Named> {
    let mut found = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('%') {
            continue;
        }
        let include = line.to_ascii_lowercase().starts_with("#include");
        let function = line.contains("FunctionPath");
        let mut add = |name: &str| {
            found.push(Named {
                name: name.to_owned(),
                include,
                function,
            });
        };
        let (quoted, plain) = split_quotes(line);
        quoted.iter().for_each(|name| add(name));
        plain
            .split(|c: char| c.is_whitespace() || "=,;{}()[]".contains(c))
            .filter(|word| function || word.contains('.') || word.contains('/'))
            .filter(|word| !word.is_empty() && *word != "." && *word != "..")
            .for_each(&mut add);
    }
    found
}

/// The quoted texts of a line, and the rest of it up to a comment.
fn split_quotes(line: &str) -> (Vec<String>, String) {
    let mut quoted = Vec::new();
    let mut plain = String::new();
    let mut open: Option<(char, String)> = None;
    for c in line.chars() {
        match open.take() {
            Some((quote, text)) if c == quote => quoted.push(text),
            Some((quote, mut text)) => {
                text.push(c);
                open = Some((quote, text));
            }
            None if c == '\'' || c == '"' => open = Some((c, String::new())),
            None if c == '%' => break,
            None => plain.push(c),
        }
    }
    (quoted, plain)
}

/// Writes `bytes` at `relative` under `stage`. A path that would leave the stage is refused.
fn copy_into(stage: &Path, relative: &str, bytes: &[u8]) -> Result<(), String> {
    let inside = inside(Path::new(relative))
        .ok_or_else(|| format!("{relative} is outside the workspace"))?;
    let target = stage.join(inside);
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder).map_err(|err| err.to_string())?;
    }
    fs::write(target, bytes).map_err(|err| err.to_string())
}
