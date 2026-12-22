//! `script.search`: plain-text search over mission files in the workspace.
//!
//! One result per matching line. Lines are cut to a fixed length, and a
//! search stops at fixed file and byte budgets. Folders are walked through
//! handles, so a link is skipped and never followed. Unreadable folders are skipped.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::action_fs::{format_relative_path, is_mission_extension};
use crate::action_types::{
    ActionError, ActionOutput, MAX_FILE_BYTES, MAX_SEARCH_BYTES, MAX_SEARCH_FILES,
    MAX_SEARCH_LINE_CHARS, MAX_SEARCH_MATCHES, RESERVED_DIR, ScriptSearchArgs, SearchMatch,
};
use crate::dir_handle::{Folder, Root};

struct Search<'a> {
    query: &'a str,
    matches: Vec<SearchMatch>,
    files_read: usize,
    bytes_read: u64,
    truncated: bool,
}

pub(crate) fn run_script_search(
    workspace_root: &Path,
    args: &ScriptSearchArgs,
) -> Result<ActionOutput, ActionError> {
    if args.query.is_empty() {
        return Err(ActionError::InvalidArguments {
            action: "script.search".to_string(),
            message: "query must not be empty".to_string(),
        });
    }
    let mut search = Search {
        query: &args.query,
        matches: Vec::new(),
        files_read: 0,
        bytes_read: 0,
        truncated: false,
    };
    // A workspace that cannot be opened gives no results, as an unreadable folder does.
    if let Ok(root) = Root::open(workspace_root) {
        search_dir(&root, &[], &mut search);
    }
    Ok(ActionOutput::ScriptSearch {
        matches: search.matches,
        truncated: search.truncated,
    })
}

/// Searches the folder at `parts` below the root. Links are skipped.
fn search_dir(root: &Root, parts: &[OsString], search: &mut Search<'_>) {
    let Ok(folder) = root.folder(parts, false) else {
        return;
    };
    let Ok(mut entries) = folder.list() else {
        return;
    };
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    for (name, kind) in entries {
        if search.truncated {
            return;
        }
        if kind.is_dir() {
            if !name.to_string_lossy().eq_ignore_ascii_case(RESERVED_DIR) {
                let mut child = parts.to_vec();
                child.push(name);
                search_dir(root, &child, search);
            }
            continue;
        }
        // Files over the size limit are skipped, as before the folder walk moved to handles.
        if !kind.is_file() || !is_mission_extension(Path::new(&name)) {
            continue;
        }
        match folder.file_len(&name) {
            Ok(len) if len <= MAX_FILE_BYTES => {}
            _ => continue,
        }
        let mut relative: PathBuf = parts.iter().collect();
        relative.push(&name);
        search_file(&folder, &name, &relative, search);
    }
}

/// Reads one mission file through `folder` and adds its matching lines.
/// `relative` is the file's path from the workspace root, for the results.
fn search_file(folder: &Folder<'_>, name: &OsStr, relative: &Path, search: &mut Search<'_>) {
    if search.files_read >= MAX_SEARCH_FILES || search.bytes_read >= MAX_SEARCH_BYTES {
        search.truncated = true;
        return;
    }
    let remaining = MAX_SEARCH_BYTES - search.bytes_read;
    let limit = MAX_FILE_BYTES.min(remaining);
    // Reads one byte past the limit, so growth past the cap is seen.
    let Ok(Some(bytes)) = folder.read(name, limit + 1) else {
        return;
    };
    search.files_read += 1;
    search.bytes_read += bytes.len() as u64;
    if bytes.len() as u64 > limit {
        search.truncated = true;
        return;
    }
    let Ok(text) = String::from_utf8(bytes) else {
        return;
    };
    let relative = format_relative_path(relative);
    for (idx, line) in text.lines().enumerate() {
        if !line.contains(search.query) {
            continue;
        }
        if search.matches.len() >= MAX_SEARCH_MATCHES {
            search.truncated = true;
            return;
        }
        let (line_text, text_cut) = cut_line(line, MAX_SEARCH_LINE_CHARS);
        search.matches.push(SearchMatch {
            path: relative.clone(),
            line: idx + 1,
            text: line_text,
            text_cut,
        });
    }
}

/// Cuts `line` to at most `max_chars` characters, on a character boundary.
fn cut_line(line: &str, max_chars: usize) -> (String, bool) {
    match line.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => (line[..byte_idx].to_string(), true),
        None => (line.to_string(), false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_uses_actual_bytes_and_refuses_growth_past_cap() {
        let dir = std::env::temp_dir().join(format!("gmat-search-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("directory");
        let file = dir.join("grown.script");
        std::fs::write(&file, vec![b'a'; (MAX_FILE_BYTES + 1) as usize]).expect("file");
        let root = Root::open(&dir).expect("root");
        let folder = root.folder(&[], false).expect("folder");
        let mut search = Search {
            query: "a",
            matches: Vec::new(),
            files_read: 0,
            bytes_read: 0,
            truncated: false,
        };
        search_file(
            &folder,
            OsStr::new("grown.script"),
            Path::new("grown.script"),
            &mut search,
        );
        assert!(search.truncated);
        assert_eq!(search.bytes_read, MAX_FILE_BYTES + 1);
        assert!(search.matches.is_empty());
        std::fs::remove_file(&file).expect("remove file");
        std::fs::remove_dir(&dir).expect("remove directory");
    }
}
