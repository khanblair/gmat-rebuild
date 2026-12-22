//! `script.search`: plain-text search over mission files in the workspace.
//!
//! One result per matching line. Lines are cut to a fixed length, and a
//! search stops at fixed file and byte budgets. Unreadable folders are skipped.

use std::fs;
use std::path::{Path, PathBuf};

use crate::action_fs::{format_relative_path, is_mission_extension};
use crate::action_types::{
    ActionError, ActionOutput, MAX_FILE_BYTES, MAX_SEARCH_BYTES, MAX_SEARCH_FILES,
    MAX_SEARCH_LINE_CHARS, MAX_SEARCH_MATCHES, RESERVED_DIR, ScriptSearchArgs, SearchMatch,
};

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
    search_dir(workspace_root, workspace_root, &mut search);
    Ok(ActionOutput::ScriptSearch {
        matches: search.matches,
        truncated: search.truncated,
    })
}

fn search_dir(workspace_root: &Path, dir: &Path, search: &mut Search<'_>) {
    // An unreadable folder is skipped, so one bad folder does not fail the search.
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = read_dir
        .filter_map(|res| res.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();

    for entry in entries {
        if search.truncated {
            return;
        }
        let Ok(meta) = fs::symlink_metadata(&entry) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            let is_reserved = entry
                .file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(RESERVED_DIR));
            if !is_reserved {
                search_dir(workspace_root, &entry, search);
            }
            continue;
        }
        if !meta.is_file() || !is_mission_extension(&entry) || meta.len() > MAX_FILE_BYTES {
            continue;
        }
        search_file(workspace_root, &entry, meta.len(), search);
    }
}

fn search_file(workspace_root: &Path, file_path: &Path, size: u64, search: &mut Search<'_>) {
    if search.files_read >= MAX_SEARCH_FILES
        || search.bytes_read.saturating_add(size) > MAX_SEARCH_BYTES
    {
        search.truncated = true;
        return;
    }
    search.files_read += 1;
    search.bytes_read += size;

    let Ok(bytes) = fs::read(file_path) else {
        return;
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return;
    };
    let Ok(rel) = file_path.strip_prefix(workspace_root) else {
        return;
    };
    let relative = format_relative_path(rel);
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
