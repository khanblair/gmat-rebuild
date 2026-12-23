//! Facts about a mission script and its `#Include` files that decide whether
//! a completed run can be trusted.
//!
//! The facts are read from the script text. Anything the reader cannot settle
//! is reported as a risk, so the caller marks the run `unverified` rather than
//! `completed`.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::run_check::is_python_path;

/// Include levels below the mission script that are read.
pub const MAX_INCLUDE_DEPTH: usize = 4;
/// Include files read for one script.
pub const MAX_INCLUDE_FILES: usize = 64;
/// Bytes read from one include file.
pub const MAX_INCLUDE_BYTES: u64 = 2 * 1024 * 1024;

/// What the script text says about functions, solvers and progress flags.
///
/// There is no `Default`: a value must come from [`ScriptFacts::analyze`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptFacts {
    include_hashes: Vec<(PathBuf, String)>,
    creates_function: bool,
    has_solver_command: bool,
    solver_names: BTreeSet<String>,
    solver_name_unknown: bool,
    hidden_solvers: BTreeSet<String>,
    hidden_unknown: bool,
    looped_solvers: BTreeSet<String>,
    looped_unknown: bool,
}

impl ScriptFacts {
    pub(crate) fn include_hashes(&self) -> &[(PathBuf, String)] {
        &self.include_hashes
    }
    /// Reads the facts of a mission script.
    ///
    /// `mission_dir` and `mission_file` must be canonical. Includes resolve
    /// only inside `mission_dir`.
    #[must_use]
    pub fn analyze(mission_dir: &Path, mission_file: &Path, script: &[u8]) -> Self {
        let mut walker = Walker::new(mission_dir);
        walker.chain.push(mission_file.to_path_buf());
        let text = decode(script);
        walker.walk(&text, mission_dir, 0);
        walker.facts
    }

    /// True when a script or an included file creates a `GmatFunction`.
    /// GMAT does not report solver status for commands inside a function.
    #[must_use]
    pub const fn creates_function(&self) -> bool {
        self.creates_function
    }

    /// True when the script has a `Target` or `Optimize` command.
    #[must_use]
    pub const fn has_solver_command(&self) -> bool {
        self.has_solver_command
    }

    /// Solver names used by `Target` and `Optimize` commands.
    #[must_use]
    pub const fn solver_names(&self) -> &BTreeSet<String> {
        &self.solver_names
    }

    /// True when a `Target` or `Optimize` name could not be read.
    #[must_use]
    pub const fn solver_name_unknown(&self) -> bool {
        self.solver_name_unknown
    }

    /// True when a solver run inside a loop may be hidden from failure checks:
    /// its `ShowProgress` is not `true`, and it also runs inside a loop or
    /// another `Target` or `Optimize`. A name that could not be read matches
    /// any name.
    #[must_use]
    pub fn may_hide_loop_failure(&self) -> bool {
        if self.hidden_solvers.is_empty() && !self.hidden_unknown {
            return false;
        }
        if self.looped_solvers.is_empty() && !self.looped_unknown {
            return false;
        }
        if self.hidden_unknown || self.looped_unknown {
            return true;
        }
        self.hidden_solvers
            .intersection(&self.looped_solvers)
            .next()
            .is_some()
    }
}

/// Mutable state while the script and its includes are read in order.
struct Walker {
    mission_dir: PathBuf,
    chain: Vec<PathBuf>,
    blocks: Vec<Block>,
    files_read: usize,
    facts: ScriptFacts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block {
    Loop,
    Solver,
}

/// One piece of script text, in order.
#[derive(Debug, PartialEq, Eq)]
enum Item {
    Statement(String),
    /// `#Include`. `None` when the file name could not be read.
    Include(Option<String>),
}

impl Walker {
    fn new(mission_dir: &Path) -> Self {
        Self {
            mission_dir: mission_dir.to_path_buf(),
            chain: Vec::new(),
            blocks: Vec::new(),
            files_read: 0,
            facts: ScriptFacts {
                include_hashes: Vec::new(),
                creates_function: false,
                has_solver_command: false,
                solver_names: BTreeSet::new(),
                solver_name_unknown: false,
                hidden_solvers: BTreeSet::new(),
                hidden_unknown: false,
                looped_solvers: BTreeSet::new(),
                looped_unknown: false,
            },
        }
    }

    fn walk(&mut self, text: &str, file_dir: &Path, depth: usize) {
        for item in lex(text) {
            match item {
                Item::Statement(statement) => self.statement(&statement),
                Item::Include(name) => self.include(name.as_deref(), file_dir, depth),
            }
        }
    }

    fn in_loop(&self) -> bool {
        !self.blocks.is_empty()
    }

    fn statement(&mut self, raw: &str) {
        let text = strip_prefix_ci(raw.trim(), "GMAT ").unwrap_or(raw.trim());
        let (first, rest) = split_first_word(text);
        match first.to_ascii_lowercase().as_str() {
            "" => {}
            "create" => {
                if split_first_word(rest)
                    .0
                    .eq_ignore_ascii_case("GmatFunction")
                {
                    self.facts.creates_function = true;
                }
            }
            "target" | "optimize" => self.solver_command(rest),
            "endtarget" | "endoptimize" => self.end_block(Block::Solver),
            "for" | "while" => self.blocks.push(Block::Loop),
            "endfor" | "endwhile" => self.end_block(Block::Loop),
            _ => self.show_progress(text),
        }
    }

    fn solver_command(&mut self, rest: &str) {
        self.facts.has_solver_command = true;
        let looped = self.in_loop();
        match solver_name(rest) {
            Some(name) => {
                if looped {
                    self.facts.looped_solvers.insert(name.clone());
                }
                self.facts.solver_names.insert(name);
            }
            None => {
                self.facts.solver_name_unknown = true;
                if looped {
                    self.facts.looped_unknown = true;
                }
            }
        }
        self.blocks.push(Block::Solver);
    }

    fn end_block(&mut self, kind: Block) {
        if self.blocks.last() == Some(&kind) {
            self.blocks.pop();
        }
    }

    /// Records `<name>.ShowProgress = <value>` where the value is not `true`.
    fn show_progress(&mut self, text: &str) {
        let Some((lhs, rhs)) = text.split_once('=') else {
            return;
        };
        let lhs = lhs.trim();
        let suffix = ".showprogress";
        if lhs.len() < suffix.len() || !lhs.is_char_boundary(lhs.len() - suffix.len()) {
            return;
        }
        let split = lhs.len() - suffix.len();
        if !lhs[split..].eq_ignore_ascii_case(suffix) {
            return;
        }
        if rhs.trim().eq_ignore_ascii_case("true") {
            return;
        }
        let name = lhs[..split].trim();
        if is_identifier(name) {
            self.facts.hidden_solvers.insert(name.to_string());
        } else {
            self.facts.hidden_unknown = true;
        }
    }

    fn include(&mut self, name: Option<&str>, file_dir: &Path, depth: usize) {
        let Some(path) = self.resolve_include(name, file_dir, depth) else {
            self.facts.creates_function = true;
            return;
        };
        let Some(text) = self.read_include(&path) else {
            self.facts.creates_function = true;
            return;
        };
        let include_dir = path
            .parent()
            .unwrap_or(self.mission_dir.as_path())
            .to_path_buf();
        self.chain.push(path);
        self.walk(&text, &include_dir, depth + 1);
        self.chain.pop();
    }

    /// Returns the canonical include path, or `None` when it cannot be read
    /// safely: missing, outside the mission folder, ambiguous, cyclic or too deep.
    fn resolve_include(
        &self,
        name: Option<&str>,
        file_dir: &Path,
        depth: usize,
    ) -> Option<PathBuf> {
        let name = name?;
        if depth >= MAX_INCLUDE_DEPTH || Path::new(name).is_absolute() {
            return None;
        }
        let mut found: Vec<PathBuf> = Vec::new();
        for base in [self.mission_dir.as_path(), file_dir] {
            let Ok(canonical) = fs::canonicalize(base.join(name)) else {
                continue;
            };
            if canonical.starts_with(&self.mission_dir)
                && canonical.is_file()
                && !found.contains(&canonical)
            {
                found.push(canonical);
            }
        }
        if found.len() != 1 {
            return None;
        }
        let path = found.swap_remove(0);
        // Checked on the resolved path, so a link to a `.py` file is refused too.
        if is_python_path(&path) {
            return None;
        }
        if self.chain.contains(&path) || self.files_read >= MAX_INCLUDE_FILES {
            return None;
        }
        Some(path)
    }

    fn read_include(&mut self, path: &Path) -> Option<String> {
        let file = File::open(path).ok()?;
        let mut bytes = Vec::new();
        file.take(MAX_INCLUDE_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > MAX_INCLUDE_BYTES {
            return None;
        }
        self.files_read += 1;
        self.facts
            .include_hashes
            .push((path.to_path_buf(), crate::audit::sha256_hex(&bytes)));
        Some(decode(&bytes))
    }
}

/// Splits script text into statements and `#Include` directives.
///
/// Comments (`%` to the end of the line) are removed. `...` joins a line to the
/// next one. A bare carriage return ends a comment, like a newline.
fn lex(text: &str) -> Vec<Item> {
    let chars: Vec<char> = text.chars().collect();
    let mut items = Vec::new();
    let mut current = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '%' {
            i = skip_to_line_end(&chars, i);
            continue;
        }
        if c == '\'' || c == '"' {
            i = copy_quoted(&chars, i, &mut current);
            continue;
        }
        if c == ';' {
            push_statement(&mut items, &mut current);
            i += 1;
            continue;
        }
        if c == '#' && starts_with_ci(&chars, i + 1, "include") {
            push_statement(&mut items, &mut current);
            let line_end = skip_to_line_end(&chars, i);
            let body_start = (i + "#include".len()).min(line_end);
            items.push(Item::Include(include_name(&chars[body_start..line_end])));
            i = line_end;
            continue;
        }
        if c == '.' && starts_with_ci(&chars, i, "...") {
            i = skip_continuation(&chars, i + 3);
            current.push(' ');
            continue;
        }
        if c == '\r' || c == '\n' {
            push_statement(&mut items, &mut current);
        } else {
            current.push(c);
        }
        i += 1;
    }
    push_statement(&mut items, &mut current);
    items
}

fn push_statement(items: &mut Vec<Item>, current: &mut String) {
    let trimmed = current.trim();
    if !trimmed.is_empty() {
        items.push(Item::Statement(trimmed.to_string()));
    }
    current.clear();
}

/// Returns the index of the newline (or the end) that closes the line at `i`.
fn skip_to_line_end(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && chars[i] != '\n' && chars[i] != '\r' {
        i += 1;
    }
    i
}

/// Copies a quoted string, quotes included, and returns the index after it.
/// An unclosed quote stops before the line ending.
fn copy_quoted(chars: &[char], start: usize, out: &mut String) -> usize {
    let quote = chars[start];
    let mut i = start;
    out.push(quote);
    i += 1;
    while i < chars.len() && chars[i] != '\r' && chars[i] != '\n' {
        out.push(chars[i]);
        i += 1;
        if chars[i - 1] == quote {
            break;
        }
    }
    i
}

/// Skips spaces after `...`, and the newline that follows them.
fn skip_continuation(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
        i += 1;
    }
    if i < chars.len() && chars[i] == '\r' {
        i += 1;
    }
    if i < chars.len() && chars[i] == '\n' {
        i += 1;
    }
    i
}

fn starts_with_ci(chars: &[char], at: usize, pattern: &str) -> bool {
    let mut i = at;
    for expected in pattern.chars() {
        match chars.get(i) {
            Some(c) if c.eq_ignore_ascii_case(&expected) => i += 1,
            _ => return false,
        }
    }
    true
}

/// Reads the file name after `#Include`: a quoted name, or the first word.
fn include_name(rest: &[char]) -> Option<String> {
    let rest = &rest[..skip_to_line_end(rest, 0)];
    let start = rest.iter().position(|c| !c.is_whitespace())?;
    let rest = &rest[start..];
    if rest[0] == '\'' || rest[0] == '"' {
        let end = rest[1..].iter().position(|c| *c == rest[0])?;
        let name: String = rest[1..=end].iter().collect();
        return (!name.is_empty()).then_some(name);
    }
    let end = rest
        .iter()
        .position(|c| c.is_whitespace())
        .unwrap_or(rest.len());
    let name: String = rest[..end].iter().collect();
    (!name.is_empty()).then_some(name)
}

/// Decodes script bytes, drops a UTF-8 byte order mark, and replaces bad bytes.
fn decode(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let text: &str = &text;
    text.strip_prefix('\u{feff}').unwrap_or(text).to_string()
}

fn split_first_word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    (&text[..end], text[end..].trim_start())
}

fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

/// Reads the solver name after `Target` or `Optimize`, skipping one quoted label.
fn solver_name(rest: &str) -> Option<String> {
    let line_end = rest.find(['\r', '\n']).unwrap_or(rest.len());
    let rest = &rest[..line_end];
    let mut rest = rest.trim_start();
    if rest.starts_with('\'') {
        let end = rest[1..].find('\'')?;
        rest = rest[end + 2..].trim_start();
    }
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    let name = &rest[..end];
    is_identifier(name).then(|| name.to_string())
}

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}
