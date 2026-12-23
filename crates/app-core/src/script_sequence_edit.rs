//! Text edits for the sequence actions: set one command, and insert, move or remove
//! whole commands. Each function takes the current text and its parsed script, and
//! returns the whole new text. Only the lines of the named commands change. The
//! comment lines directly above a command move with it.

use crate::script_lex::Script;
use crate::script_resources::{Refusal, refuse};
use crate::script_sequence::{
    Block, Class, Command, build_tree, find_at_line, kind_of, misplaced_solver, sequence,
};

/// Where new lines go: the byte offset of a line start, the indent for the lines,
/// and the solver block that holds that position.
struct Place {
    at: usize,
    indent: String,
    solver: Option<Block>,
}

/// The line break the file uses: CRLF when the file has one, otherwise LF.
fn eol_of(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// The byte offset just after the line break that closes the line holding `offset`,
/// or the end of the text when that line has no break.
fn line_after(text: &str, offset: usize) -> usize {
    text[offset..]
        .find('\n')
        .map_or(text.len(), |index| offset + index + 1)
}

/// The leading spaces and tabs of the line that starts at `line_start`.
fn indent_at(text: &str, line_start: usize) -> String {
    text[line_start..]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect()
}

/// The indent of the line that holds statement `index`.
fn indent_of(text: &str, script: &Script, index: usize) -> String {
    indent_at(text, script.line_start_of(script.statements[index].start))
}

/// The command that starts on `line`, or a refusal when none does.
fn command_at(cmds: &[Command], line: usize) -> Result<(&Command, Option<Block>), Refusal> {
    find_at_line(cmds, line, None)
        .ok_or_else(|| Refusal(format!("there is no command that starts on line {line}")))
}

/// Reads new command text. Every statement must end with `;` on its own line, and
/// the text may not hold `BeginMissionSequence` or `#Include`.
fn parse_snippet(text: &str) -> Result<Script, Refusal> {
    let bytes = text.as_bytes();
    let lone_cr = bytes
        .iter()
        .enumerate()
        .any(|(index, &byte)| byte == b'\r' && bytes.get(index + 1) != Some(&b'\n'));
    if lone_cr {
        return refuse(
            "the new text holds a carriage return that is not part of CRLF; use LF or CRLF line ends",
        );
    }
    let script = match Script::parse(text) {
        Ok(script) => script,
        Err(err) => {
            return refuse(format!(
                "the new text cannot be read: line {}: {}",
                err.line, err.reason
            ));
        }
    };
    if script.begin.is_some() || !script.includes.is_empty() {
        return refuse("the new text may not hold BeginMissionSequence or #Include");
    }
    for stmt in &script.statements {
        if text.as_bytes().get(stmt.semi) != Some(&b';') {
            return refuse(format!(
                "line {}: each command must end with ';' before its line ends",
                script.line_of(stmt.start)
            ));
        }
    }
    Ok(script)
}

/// Replaces `text[start..end]` with `with`.
fn splice(text: &str, start: usize, end: usize, with: &str) -> String {
    format!("{}{}{}", &text[..start], with, &text[end..])
}

/// Reads an edited mission back. It must parse, `sequence()` must accept it (so the
/// block structure and the command cap hold), and it must hold `statements` statements,
/// the count the edit should give. A comment or a quote in new text can swallow the
/// statements after it on the same line; the count catches that.
fn read_back(edited: &str, statements: usize) -> Result<Script, Refusal> {
    let script = match Script::parse(edited) {
        Ok(script) => script,
        Err(err) => {
            return refuse(format!(
                "the edited mission cannot be read: line {}: {}",
                err.line, err.reason
            ));
        }
    };
    sequence(&script)?;
    if script.statements.len() != statements {
        return refuse("the edit would change more statements than the one it names");
    }
    Ok(script)
}

/// Refuses an edit that changed any statement but the one at `target`. Both scripts
/// must hold the same number of statements.
fn same_outside(
    text: &str,
    old: &Script,
    edited: &str,
    new: &Script,
    target: usize,
) -> Result<(), Refusal> {
    for (index, (before, after)) in old.statements.iter().zip(&new.statements).enumerate() {
        if index != target && text[before.start..before.end] != edited[after.start..after.end] {
            return refuse(format!(
                "line {}: the edit would change a command it does not name",
                old.line_of(before.start)
            ));
        }
    }
    Ok(())
}

/// Whether a line holds only ASCII whitespace. A line with a Unicode space is not blank.
fn is_blank(line: &str) -> bool {
    line.bytes().all(|byte| byte.is_ascii_whitespace())
}

/// Gives each non-blank line of `block` the indent `base`, keeping the lines' own
/// relative indent. Every line ends with `eol`.
pub(crate) fn reindent(block: &str, base: &str, eol: &str) -> String {
    let lines: Vec<&str> = block.lines().collect();
    let common = lines
        .iter()
        .filter(|line| !is_blank(line))
        .map(|line| line.len() - line.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0);
    let mut out = String::new();
    for line in lines {
        if !is_blank(line) {
            out.push_str(base);
            out.push_str(&line[common..]);
        }
        out.push_str(eol);
    }
    out
}

/// Inserts `block` (whole lines) at `at`, which must be a line start or the end of the text.
fn insert_at(text: &str, at: usize, block: &str) -> String {
    let lead = if at == text.len() && !text.is_empty() && !text.ends_with('\n') {
        eol_of(text)
    } else {
        ""
    };
    format!("{}{lead}{block}{}", &text[..at], &text[at..])
}

/// Where a command goes after `after`, or at the top of the sequence when `None`.
fn destination(
    text: &str,
    script: &Script,
    cmds: &[Command],
    after: Option<usize>,
) -> Result<Place, Refusal> {
    let Some(begin) = script.begin else {
        return refuse("the mission has no BeginMissionSequence");
    };
    match after {
        None => {
            let at = line_after(text, script.statements[begin].semi);
            if script
                .statements
                .get(begin + 1)
                .is_some_and(|next| next.start < at)
            {
                return refuse(
                    "BeginMissionSequence shares a line with a command, so there is no free line; put it on its own line",
                );
            }
            let indent_stmt = cmds.first().map_or(begin, |first| first.stmt);
            Ok(Place {
                at,
                indent: indent_of(text, script, indent_stmt),
                solver: None,
            })
        }
        Some(line) => {
            let (cmd, solver) = command_at(cmds, line)?;
            let at = line_after(text, script.statements[cmd.end_stmt].semi);
            if script
                .statements
                .get(cmd.end_stmt + 1)
                .is_some_and(|next| next.start < at)
            {
                return refuse(format!(
                    "line {line}: another command shares its last line, so the new lines cannot go after it"
                ));
            }
            Ok(Place {
                at,
                indent: indent_of(text, script, cmd.stmt),
                solver,
            })
        }
    }
}

/// The start of the comment lines directly above a command, given the start of its first line.
/// A blank line or a statement line ends the run of comments.
fn lead_in_start(text: &str, mut start: usize) -> usize {
    while start > 0 {
        let prev_end = start - 1;
        let prev_start = text[..prev_end].rfind('\n').map_or(0, |index| index + 1);
        if !text[prev_start..prev_end].trim_start().starts_with('%') {
            break;
        }
        start = prev_start;
    }
    start
}

/// The byte range of a command's whole lines: its lead-in comments, its statements and
/// its last line. Refuses a branch marker, and a command whose lines hold other statements
/// or an include.
fn whole_lines(text: &str, script: &Script, cmd: &Command) -> Result<(usize, usize), Refusal> {
    if cmd.class == Class::Else {
        return refuse(format!(
            "line {}: an Else or ElseIf cannot be moved or removed alone",
            cmd.line
        ));
    }
    let first = script.line_start_of(script.statements[cmd.stmt].start);
    let start = lead_in_start(text, first);
    let end = line_after(text, script.statements[cmd.end_stmt].semi);
    let own = cmd.stmt..=cmd.end_stmt;
    for (index, stmt) in script.statements.iter().enumerate() {
        if !own.contains(&index) && stmt.start < end && stmt.end > start {
            return refuse(format!(
                "line {}: a statement on the same line is not part of the command, so its lines cannot be moved",
                script.line_of(stmt.start)
            ));
        }
    }
    for inc in &script.includes {
        if inc.start < end && inc.end > start {
            return refuse(format!(
                "line {}: a #Include shares a line with the command",
                script.line_of(inc.start)
            ));
        }
    }
    Ok((start, end))
}

/// The branch of an `If` that byte offset `at` sits in: the number of its `Else` and
/// `ElseIf` markers that start before `at`.
fn branch_index(cmd: &Command, script: &Script, at: usize) -> usize {
    let is_passed_marker =
        |child: &&Command| child.class == Class::Else && script.statements[child.stmt].start < at;
    cmd.children.iter().filter(is_passed_marker).count()
}

/// The `If` blocks that hold byte offset `at`, outermost first. Each pair is the statement
/// index of the `If` and the branch that `at` sits in: 0 for the body before its first
/// `Else` or `ElseIf`, 1 after the first, and so on. Blocks that do not hold `at` are left out.
fn branches_at(cmds: &[Command], script: &Script, at: usize) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for cmd in cmds {
        let open = script.statements[cmd.stmt].start;
        let close = script.statements[cmd.end_stmt].start;
        if cmd.class == Class::Open(Block::If) && open < at && at <= close {
            found.push((cmd.stmt, branch_index(cmd, script, at)));
        }
        found.extend(branches_at(&cmd.children, script, at));
    }
    found
}

/// Replaces the text of one command with `new_text`. The new text must be one command of
/// the same kind. For a branch, only its opening line is replaced.
pub(crate) fn set_command(
    text: &str,
    script: &Script,
    line: usize,
    new_text: &str,
) -> Result<String, Refusal> {
    let cmds = sequence(script)?;
    let (cmd, _) = command_at(&cmds, line)?;
    let old = &script.statements[cmd.stmt];
    let start = script.line_start_of(old.start);
    let end = line_after(text, old.semi);
    if script
        .statements
        .iter()
        .enumerate()
        .any(|(index, stmt)| index != cmd.stmt && stmt.start < end && stmt.end > start)
    {
        return refuse(format!(
            "line {line}: another command shares its lines; edit the script directly"
        ));
    }
    let snippet = parse_snippet(new_text)?;
    if snippet.statements.len() != 1 {
        return refuse("the new text must be exactly one command");
    }
    let stmt = &snippet.statements[0];
    let (kind, class) = kind_of(stmt, snippet.line_of(stmt.start))?;
    if kind != cmd.kind || class != cmd.class {
        return refuse(format!(
            "the new command must be a {} like the old one",
            cmd.kind
        ));
    }
    let edited = splice(text, old.start, old.end, new_text.trim());
    let new = read_back(&edited, script.statements.len())?;
    same_outside(text, script, &edited, &new, cmd.stmt)?;
    Ok(edited)
}

/// Inserts new command text after the command that starts on `after`, or at the top of
/// the sequence when `after` is `None`. The lines take the indent of their neighbour.
pub(crate) fn insert_commands(
    text: &str,
    script: &Script,
    after: Option<usize>,
    new_text: &str,
) -> Result<String, Refusal> {
    let cmds = sequence(script)?;
    let snippet = parse_snippet(new_text)?;
    let place = destination(text, script, &cmds, after)?;
    build_tree(&snippet, 0, snippet.statements.len(), place.solver)?;
    let block = reindent(
        new_text.trim_matches(['\r', '\n']),
        &place.indent,
        eol_of(text),
    );
    let edited = insert_at(text, place.at, &block);
    read_back(&edited, script.statements.len() + snippet.statements.len())?;
    Ok(edited)
}

/// Moves one whole command, with its lead-in comments, after the command that starts on
/// `after` (or to the top of the sequence when `after` is `None`).
pub(crate) fn move_command(
    text: &str,
    script: &Script,
    line: usize,
    after: Option<usize>,
) -> Result<String, Refusal> {
    let cmds = sequence(script)?;
    let (cmd, _) = command_at(&cmds, line)?;
    let (start, end) = whole_lines(text, script, cmd)?;
    let place = destination(text, script, &cmds, after)?;
    if place.at > start && place.at < end {
        return refuse(format!("line {line}: a command cannot move into itself"));
    }
    if place.at == start || place.at == end {
        return refuse(format!("line {line}: the command is already at that place"));
    }
    if misplaced_solver(std::slice::from_ref(cmd), place.solver).is_some() {
        return refuse(format!(
            "line {line}: a {} must stay inside its solver block",
            cmd.kind
        ));
    }
    // Refuse when the source and the destination sit in different branches of one
    // enclosing `If`, at any depth. A move out of every branch is allowed.
    let from = branches_at(&cmds, script, script.statements[cmd.stmt].start);
    let to = branches_at(&cmds, script, place.at);
    let crossed = from.iter().any(|(block, branch)| {
        to.iter()
            .any(|(other, target)| other == block && target != branch)
    });
    if crossed {
        return refuse("a command cannot move across Else or ElseIf; edit the script directly");
    }
    let eol = eol_of(text);
    let moved = reindent(&text[start..end], &place.indent, eol);
    let edited = if place.at > end {
        let lead = if place.at == text.len() && !text.ends_with('\n') {
            eol
        } else {
            ""
        };
        format!(
            "{}{}{lead}{moved}{}",
            &text[..start],
            &text[end..place.at],
            &text[place.at..]
        )
    } else {
        format!(
            "{}{moved}{}{}",
            &text[..place.at],
            &text[place.at..start],
            &text[end..]
        )
    };
    read_back(&edited, script.statements.len())?;
    Ok(edited)
}

/// Removes one whole command, with its lead-in comments and every command in its body.
pub(crate) fn remove_command(text: &str, script: &Script, line: usize) -> Result<String, Refusal> {
    let cmds = sequence(script)?;
    let (cmd, _) = command_at(&cmds, line)?;
    let (start, end) = whole_lines(text, script, cmd)?;
    let removed = cmd.end_stmt - cmd.stmt + 1;
    let edited = splice(text, start, end, "");
    read_back(&edited, script.statements.len() - removed)?;
    Ok(edited)
}
