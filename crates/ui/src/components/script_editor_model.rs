//! Plain logic behind the GMAT script editor: sync states, diagnostics, completion,
//! find, go to line, and the comment and indent edits. Nothing here needs a window,
//! so the rules can be tested directly. Each function works on the lines it touches,
//! not on a copy of the whole script, so a long script stays cheap per edit.

use std::ops::Range;

/// Spaces added or removed per indent step. GMAT's own examples use three.
pub const INDENT_TEXT: &str = "   ";

/// The GMAT comment character.
pub const COMMENT_CHAR: char = '%';

/// Sync state between the script text and the GUI model. Shown with its word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScriptSyncState {
    /// The script and the GUI agree.
    Synchronized,
    /// The GUI changed the mission; the script has not been updated yet.
    GuiModified,
    /// The script changed; the GUI has not been updated yet.
    ScriptModified,
    /// Both sides changed and the caller has not chosen a winner.
    Unsynchronized,
    /// The script cannot be edited right now.
    ReadOnly,
}

impl ScriptSyncState {
    pub const ALL: [ScriptSyncState; 5] = [
        ScriptSyncState::Synchronized,
        ScriptSyncState::GuiModified,
        ScriptSyncState::ScriptModified,
        ScriptSyncState::Unsynchronized,
        ScriptSyncState::ReadOnly,
    ];

    /// Short label shown beside the editor. Always shown with the state's icon.
    pub fn label(self) -> &'static str {
        match self {
            ScriptSyncState::Synchronized => "Synchronized",
            ScriptSyncState::GuiModified => "Changed in GUI",
            ScriptSyncState::ScriptModified => "Script modified",
            ScriptSyncState::Unsynchronized => "Not in sync",
            ScriptSyncState::ReadOnly => "Read only",
        }
    }

    /// One sentence that says what the state means and what the user can do.
    pub fn detail(self) -> &'static str {
        match self {
            ScriptSyncState::Synchronized => "The script matches the mission.",
            ScriptSyncState::GuiModified => {
                "The mission changed in the GUI. Save and sync to update the script."
            }
            ScriptSyncState::ScriptModified => "The script changed. Sync to update the GUI.",
            ScriptSyncState::Unsynchronized => {
                "The script and the GUI both changed. Choose which side wins."
            }
            ScriptSyncState::ReadOnly => "Editing is off. Unlock the script to edit it.",
        }
    }

    /// Read-only blocks every edit, including comment, indent and replace.
    pub fn blocks_editing(self) -> bool {
        self == ScriptSyncState::ReadOnly
    }
}

/// Severity of a diagnostic from the engine or the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Info,
}

impl DiagnosticSeverity {
    pub fn label(self) -> &'static str {
        match self {
            DiagnosticSeverity::Error => "Error",
            DiagnosticSeverity::Warning => "Warning",
            DiagnosticSeverity::Info => "Info",
        }
    }
}

/// One problem on one line. Lines count from 1, as GMAT and the line numbers show them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptDiagnostic {
    pub line: usize,
    pub severity: DiagnosticSeverity,
    pub message: String,
}

/// Names the caller supplies for completion: resource type names after `Create`,
/// and field names after `Name.`. Only these names are ever offered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompletionSource {
    resource_types: Vec<String>,
    fields: Vec<(String, Vec<String>)>,
}

impl CompletionSource {
    pub fn new(resource_types: Vec<String>) -> Self {
        Self {
            resource_types,
            fields: Vec::new(),
        }
    }

    /// Adds the field names of one resource. `resource` is the name used in the script.
    pub fn with_fields(mut self, resource: impl Into<String>, fields: Vec<String>) -> Self {
        self.fields.push((resource.into(), fields));
        self
    }

    /// Items that fit the text typed before the cursor on the current line.
    /// Returns nothing when the cursor is not after `Create <partial>` or `Name.<partial>`.
    pub fn items_for(&self, line_before_cursor: &str) -> Vec<String> {
        let (before, prefix) = split_identifier(line_before_cursor);
        if let Some(rest) = before.trim_start().strip_prefix("Create") {
            if !rest.is_empty() && rest.chars().all(char::is_whitespace) {
                return filter_prefix(self.resource_types.iter(), prefix);
            }
            return Vec::new();
        }
        if let Some(head) = before.strip_suffix('.') {
            let (_, object) = split_identifier(head);
            if let Some((_, names)) = self.fields.iter().find(|(name, _)| name == object) {
                return filter_prefix(names.iter(), prefix);
            }
        }
        Vec::new()
    }
}

fn filter_prefix<'a>(names: impl Iterator<Item = &'a String>, prefix: &str) -> Vec<String> {
    names
        .filter(|name| name.starts_with(prefix) && name.as_str() != prefix)
        .cloned()
        .collect()
}

fn is_identifier_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Splits a line into the text before its trailing identifier and that identifier.
fn split_identifier(text: &str) -> (&str, &str) {
    let start = text
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_identifier_char(*c))
        .last()
        .map_or(text.len(), |(i, _)| i);
    (&text[..start], &text[start..])
}

/// Byte offset where the line containing `offset` starts.
pub fn line_start(text: &str, offset: usize) -> usize {
    let offset = offset.min(text.len());
    text[..offset].rfind('\n').map_or(0, |i| i + 1)
}

/// Byte offset of the line break that ends the line containing `offset`, or the text end.
pub fn line_end(text: &str, offset: usize) -> usize {
    let offset = offset.min(text.len());
    text[offset..].find('\n').map_or(text.len(), |i| offset + i)
}

/// Byte offset of the first character of 1-based `line`. `None` if the script is shorter.
pub fn line_offset(text: &str, line: usize) -> Option<usize> {
    if line == 0 {
        return None;
    }
    if line == 1 {
        return Some(0);
    }
    text.match_indices('\n').nth(line - 2).map(|(i, _)| i + 1)
}

/// A replacement of the bytes in `range` (old text) by `replacement`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub range: Range<usize>,
    pub replacement: String,
}

impl TextEdit {
    /// Selection that covers the new text after the edit is applied.
    pub fn selection_after(&self) -> Range<usize> {
        self.range.start..self.range.start + self.replacement.len()
    }
}

/// Lines covered by a selection. An empty selection covers its line. A selection that
/// ends right after a line break does not include the next line.
fn covered_lines(text: &str, selection: &Range<usize>) -> Range<usize> {
    let start = line_start(text, selection.start);
    let mut end_probe = selection.end.max(selection.start);
    if end_probe > start && end_probe > 0 && text.as_bytes().get(end_probe - 1) == Some(&b'\n') {
        end_probe -= 1;
    }
    start..line_end(text, end_probe)
}

/// Comments the covered lines, or removes the comment when every non-blank line
/// already has one. Comment marks go before the first non-blank character.
pub fn toggle_comment(text: &str, selection: Range<usize>) -> Option<TextEdit> {
    let lines = covered_lines(text, &selection);
    let block = &text[lines.clone()];
    let all_commented = block
        .split('\n')
        .filter(|line| !line.trim().is_empty())
        .all(|line| line.trim_start().starts_with(COMMENT_CHAR));

    let mut out = String::with_capacity(block.len() + 8);
    for (index, line) in block.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if line.trim().is_empty() {
            out.push_str(line);
            continue;
        }
        let indent_len = line.len() - line.trim_start().len();
        let (indent, body) = line.split_at(indent_len);
        out.push_str(indent);
        if all_commented {
            out.push_str(body.strip_prefix(COMMENT_CHAR).unwrap_or(body));
        } else {
            out.push(COMMENT_CHAR);
            out.push_str(body);
        }
    }
    Some(TextEdit {
        range: lines,
        replacement: out,
    })
}

/// Adds one indent step to each covered line, or removes up to one step when `outdent`.
/// Blank lines are not indented.
pub fn change_indent(text: &str, selection: Range<usize>, outdent: bool) -> Option<TextEdit> {
    let lines = covered_lines(text, &selection);
    let block = &text[lines.clone()];
    let mut out = String::with_capacity(block.len() + INDENT_TEXT.len() * 4);
    for (index, line) in block.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if !outdent {
            if !line.trim().is_empty() {
                out.push_str(INDENT_TEXT);
            }
            out.push_str(line);
        } else if let Some(rest) = line.strip_prefix(INDENT_TEXT) {
            out.push_str(rest);
        } else if let Some(rest) = line.strip_prefix('\t') {
            out.push_str(rest);
        } else {
            let spaces = line.len() - line.trim_start_matches(' ').len();
            out.push_str(&line[spaces.min(INDENT_TEXT.len())..]);
        }
    }
    Some(TextEdit {
        range: lines,
        replacement: out,
    })
}

/// Next match of `needle` at or after `from`, wrapping to the start of the text.
/// Works on bytes after ASCII case folding, so offsets match the original text.
pub fn find_next(
    text: &str,
    needle: &str,
    from: usize,
    case_sensitive: bool,
) -> Option<Range<usize>> {
    if needle.is_empty() {
        return None;
    }
    let (hay, pat) = fold(text, needle, case_sensitive);
    let from = from.min(hay.len());
    hay[from..]
        .find(&pat)
        .map(|i| from + i..from + i + pat.len())
        .or_else(|| hay.find(&pat).map(|i| i..i + pat.len()))
}

/// Replaces every match of `needle`. Returns the new text and the number of replacements.
pub fn replace_all(
    text: &str,
    needle: &str,
    replacement: &str,
    case_sensitive: bool,
) -> (String, usize) {
    if needle.is_empty() {
        return (text.to_owned(), 0);
    }
    let (hay, pat) = fold(text, needle, case_sensitive);
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut count = 0;
    for (i, _) in hay.match_indices(&pat) {
        out.push_str(&text[last..i]);
        out.push_str(replacement);
        last = i + pat.len();
        count += 1;
    }
    out.push_str(&text[last..]);
    (out, count)
}

fn fold(text: &str, needle: &str, case_sensitive: bool) -> (String, String) {
    if case_sensitive {
        (text.to_owned(), needle.to_owned())
    } else {
        (text.to_ascii_lowercase(), needle.to_ascii_lowercase())
    }
}

/// The identifier the user has typed just before the cursor (empty if none).
pub fn typed_prefix(line_before_cursor: &str) -> &str {
    split_identifier(line_before_cursor).1
}

/// Sorted, owned list of diagnostics. Sorting by line keeps "next problem" simple.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiagnosticList {
    items: Vec<ScriptDiagnostic>,
}

impl DiagnosticList {
    pub fn new(mut items: Vec<ScriptDiagnostic>) -> Self {
        items.sort_by_key(|d| d.line);
        Self { items }
    }

    pub fn items(&self) -> &[ScriptDiagnostic] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Index of the first problem after `line`, wrapping to the first one.
    pub fn next_after(&self, line: usize) -> Option<usize> {
        if self.items.is_empty() {
            return None;
        }
        self.items.iter().position(|d| d.line > line).or(Some(0))
    }

    /// Whether any problem is on `line`.
    pub fn has_line(&self, line: usize) -> bool {
        self.items.iter().any(|d| d.line == line)
    }
}

#[cfg(test)]
#[path = "script_editor_perf_tests.rs"]
mod script_editor_perf_tests;
