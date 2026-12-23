//! The command tree of a mission sequence: the statements after
//! `BeginMissionSequence`, grouped into commands. A branch command (`If`, `For`,
//! `While`, `Target`, `Optimize`, `BeginScript`) owns
//! everything up to its matching end word. `Else` and `ElseIf` are markers inside
//! an `If`. Anything the reader cannot settle is refused, never guessed.
//!
//! Edits are in `script_sequence_edit.rs`.

use crate::script_lex::{Script, Statement, Token, TokenKind};
use crate::script_resources::{Refusal, refuse};

/// Most commands, counted at every depth, that one sequence may hold.
pub(crate) const MAX_SEQUENCE_COMMANDS: usize = 4096;

/// Deepest nesting of branch blocks that one sequence may hold. Every recursive walk
/// of the tree (`misplaced_solver`, `find_at_line`, the list answer, and drop) goes no
/// deeper than this.
pub(crate) const MAX_NESTING_DEPTH: usize = 64;

/// Every branch kind. Each has one opening word and one end word.
const BLOCKS: [Block; 6] = [
    Block::If,
    Block::For,
    Block::While,
    Block::Target,
    Block::Optimize,
    Block::Script,
];

/// A branch kind of the sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Block {
    If,
    For,
    While,
    Target,
    Optimize,
    Script,
}

impl Block {
    /// The word that opens this block.
    pub(crate) const fn open_word(self) -> &'static str {
        match self {
            Self::If => "If",
            Self::For => "For",
            Self::While => "While",
            Self::Target => "Target",
            Self::Optimize => "Optimize",
            Self::Script => "BeginScript",
        }
    }

    /// The word that closes this block.
    pub(crate) const fn end_word(self) -> &'static str {
        match self {
            Self::If => "EndIf",
            Self::For => "EndFor",
            Self::While => "EndWhile",
            Self::Target => "EndTarget",
            Self::Optimize => "EndOptimize",
            Self::Script => "EndScript",
        }
    }
}

/// How a command sits in the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    /// One statement with no body.
    Simple,
    /// The opening line of a branch. Its body and end word follow.
    Open(Block),
    /// `Else` or `ElseIf` inside an `If`. It has no body of its own.
    Else,
}

/// One command of the sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Command {
    /// The first word, for example `Propagate`, `Assignment`, `If` or `Else`.
    pub(crate) kind: String,
    pub(crate) class: Class,
    /// The object, solver or propagator name, when the command has one.
    pub(crate) name: Option<String>,
    /// Index of the opening statement in the script.
    pub(crate) stmt: usize,
    /// Index of the closing statement. It equals `stmt` unless this is a branch.
    pub(crate) end_stmt: usize,
    /// 1-based line of the opening statement.
    pub(crate) line: usize,
    /// 1-based line of the closing statement.
    pub(crate) end_line: usize,
    /// The commands in the body, in order. `Else` markers sit here too.
    pub(crate) children: Vec<Command>,
}

/// What one statement does to the tree.
enum Step {
    /// The statement is a command: its kind word and its class.
    Command(String, Class),
    /// The statement ends a block.
    End(Block),
}

/// A branch that is open while its body is read.
struct Frame {
    cmd: Command,
    seen_else: bool,
}

/// Reads the command tree of a mission sequence.
pub(crate) fn sequence(script: &Script) -> Result<Vec<Command>, Refusal> {
    let Some(begin) = script.begin else {
        return refuse("the mission has no BeginMissionSequence");
    };
    if script.includes.iter().any(|inc| !inc.before_begin) {
        return refuse(
            "a #Include after BeginMissionSequence is not supported by the sequence actions",
        );
    }
    build_tree(script, begin + 1, script.statements.len(), None)
}

/// Builds the command tree of `script.statements[from..to]`. `solver` is the solver
/// block around that range, or `None` at the top of the sequence.
pub(crate) fn build_tree(
    script: &Script,
    from: usize,
    to: usize,
    solver: Option<Block>,
) -> Result<Vec<Command>, Refusal> {
    let mut frames: Vec<Frame> = Vec::new();
    let mut root: Vec<Command> = Vec::new();
    let mut count = 0usize;
    for index in from..to {
        let stmt = &script.statements[index];
        let line = script.line_of(stmt.start);
        match step_of(stmt, line)? {
            Step::End(block) => close_block(&mut frames, &mut root, block, index, line)?,
            Step::Command(kind, class) => {
                check_else(&mut frames, &kind, class, line)?;
                count += 1;
                if count > MAX_SEQUENCE_COMMANDS {
                    return refuse(format!(
                        "line {line}: the sequence has more than {MAX_SEQUENCE_COMMANDS} commands"
                    ));
                }
                let cmd = Command {
                    name: name_of(stmt, &kind),
                    kind,
                    class,
                    stmt: index,
                    end_stmt: index,
                    line,
                    end_line: line,
                    children: Vec::new(),
                };
                match class {
                    Class::Open(_) => open_frame(&mut frames, cmd, line)?,
                    _ => attach(&mut frames, &mut root, cmd),
                }
            }
        }
    }
    finish(&frames, &root, solver)?;
    Ok(root)
}

/// Opens a branch at `line`. Refuses a block that would nest deeper than `MAX_NESTING_DEPTH`.
fn open_frame(frames: &mut Vec<Frame>, cmd: Command, line: usize) -> Result<(), Refusal> {
    if frames.len() >= MAX_NESTING_DEPTH {
        return refuse(format!(
            "line {line}: blocks nest deeper than {MAX_NESTING_DEPTH} levels"
        ));
    }
    frames.push(Frame {
        cmd,
        seen_else: false,
    });
    Ok(())
}

/// Ends the open branch with `block`, at statement `index`.
fn close_block(
    frames: &mut Vec<Frame>,
    root: &mut Vec<Command>,
    block: Block,
    index: usize,
    line: usize,
) -> Result<(), Refusal> {
    let Some(frame) = frames.pop() else {
        return refuse(format!(
            "line {line}: {} has no open block to end",
            block.end_word()
        ));
    };
    if frame.cmd.class != Class::Open(block) {
        return refuse(format!(
            "line {line}: {} does not match the block opened at line {}",
            block.end_word(),
            frame.cmd.line
        ));
    }
    let mut cmd = frame.cmd;
    cmd.end_stmt = index;
    cmd.end_line = line;
    attach(frames, root, cmd);
    Ok(())
}

/// Refuses an `Else` or `ElseIf` that is not inside an `If`, or that follows an `Else`.
/// An `Else` marks the open `If`, so no second one can follow it.
fn check_else(frames: &mut [Frame], kind: &str, class: Class, line: usize) -> Result<(), Refusal> {
    if class != Class::Else {
        return Ok(());
    }
    let valid = frames
        .last()
        .is_some_and(|frame| frame.cmd.class == Class::Open(Block::If) && !frame.seen_else);
    if !valid {
        return refuse(format!(
            "line {line}: {kind} must come inside an If, before its Else"
        ));
    }
    if let Some(frame) = frames.last_mut().filter(|_| kind == "Else") {
        frame.seen_else = true;
    }
    Ok(())
}

/// Refuses a tree with an open branch or a solver command outside its block.
fn finish(frames: &[Frame], root: &[Command], solver: Option<Block>) -> Result<(), Refusal> {
    if let Some(frame) = frames.last() {
        return refuse(format!(
            "line {}: {} is never closed",
            frame.cmd.line, frame.cmd.kind
        ));
    }
    if let Some(bad) = misplaced_solver(root, solver) {
        return refuse(format!(
            "line {}: {} is outside the solver block it needs",
            bad.line, bad.kind
        ));
    }
    Ok(())
}

/// Adds a finished command to the open branch, or to the top when none is open.
fn attach(frames: &mut [Frame], root: &mut Vec<Command>, cmd: Command) {
    match frames.last_mut() {
        Some(frame) => frame.cmd.children.push(cmd),
        None => root.push(cmd),
    }
}

/// Reads the first word of a statement and what it does to the tree.
fn step_of(stmt: &Statement, line: usize) -> Result<Step, Refusal> {
    let tokens = body_tokens(&stmt.tokens);
    let Some(first) = tokens.first() else {
        return refuse(format!("line {line}: a command must start with a word"));
    };
    if first.is_sym('[') {
        return Ok(Step::Command("Assignment".to_string(), Class::Simple));
    }
    if first.kind != TokenKind::Word {
        return refuse(format!("line {line}: a command must start with a word"));
    }
    let word = first.text.as_str();
    if let Some(block) = BLOCKS
        .iter()
        .copied()
        .find(|block| block.end_word() == word)
    {
        return Ok(Step::End(block));
    }
    if word == "Else" || word == "ElseIf" {
        return Ok(Step::Command(word.to_string(), Class::Else));
    }
    if let Some(block) = BLOCKS
        .iter()
        .copied()
        .find(|block| block.open_word() == word)
    {
        return Ok(Step::Command(word.to_string(), Class::Open(block)));
    }
    if tokens
        .get(1)
        .is_some_and(|next| next.is_sym('.') || next.is_sym('='))
    {
        return Ok(Step::Command("Assignment".to_string(), Class::Simple));
    }
    if word == "GMAT" {
        return Ok(Step::Command("Assignment".to_string(), Class::Simple));
    }
    // Finite burns and file thrust are plain commands in GMAT, not branches.
    if matches!(
        word,
        "BeginFiniteBurn" | "EndFiniteBurn" | "BeginFileThrust" | "EndFileThrust"
    ) {
        return Ok(Step::Command(word.to_string(), Class::Simple));
    }
    let structural = matches!(
        word,
        "Create" | "BeginMissionSequence" | "BeginFunction" | "EndFunction"
    );
    if structural || word.starts_with("Begin") || word.starts_with("End") {
        return refuse(format!(
            "line {line}: {word} is not supported in a mission sequence"
        ));
    }
    Ok(Step::Command(word.to_string(), Class::Simple))
}

/// The kind and class of one new command statement. Refuses an end word.
pub(crate) fn kind_of(stmt: &Statement, line: usize) -> Result<(String, Class), Refusal> {
    match step_of(stmt, line)? {
        Step::Command(kind, class) => Ok((kind, class)),
        Step::End(_) => refuse(format!("line {line}: an end word is not a command")),
    }
}

/// The tokens after an optional quoted description, which GMAT allows before a command.
fn body_tokens(tokens: &[Token]) -> &[Token] {
    match tokens.split_first() {
        Some((first, rest)) if first.kind == TokenKind::Quoted && !rest.is_empty() => rest,
        _ => tokens,
    }
}

/// The object, solver or propagator name of a command, when it has one.
fn name_of(stmt: &Statement, kind: &str) -> Option<String> {
    let tokens = body_tokens(&stmt.tokens);
    if kind == "Assignment" {
        return tokens
            .iter()
            .find(|token| token.kind == TokenKind::Word && token.text != "GMAT")
            .map(|token| token.text.clone());
    }
    let second = tokens.get(1)?;
    let solver = matches!(kind, "Target" | "Optimize");
    match second.kind {
        TokenKind::Quoted if solver => Some(second.text.trim_matches('\'').to_string()),
        TokenKind::Word if solver || tokens.get(2).is_some_and(|next| next.is_sym('(')) => {
            Some(second.text.clone())
        }
        _ => None,
    }
}

/// The solver blocks that can hold a solver command word, or `None` for other words.
fn solver_owners(kind: &str) -> Option<&'static [Block]> {
    match kind {
        "Vary" => Some(&[Block::Target, Block::Optimize][..]),
        "Achieve" => Some(&[Block::Target][..]),
        "Minimize" | "NonlinearConstraint" => Some(&[Block::Optimize][..]),
        _ => None,
    }
}

/// The solver block that holds the body of `cmd`, given the one around `cmd`.
pub(crate) fn inner_solver(cmd: &Command, solver: Option<Block>) -> Option<Block> {
    match cmd.class {
        Class::Open(block @ (Block::Target | Block::Optimize)) => Some(block),
        _ => solver,
    }
}

/// The first solver command that sits outside a solver block that can hold it.
/// `solver` is the solver block around the list.
pub(crate) fn misplaced_solver(cmds: &[Command], solver: Option<Block>) -> Option<&Command> {
    for cmd in cmds {
        let allowed = solver_owners(&cmd.kind)
            .is_none_or(|owners| solver.is_some_and(|block| owners.contains(&block)));
        if !allowed {
            return Some(cmd);
        }
        let inner = inner_solver(cmd, solver);
        if let Some(found) = misplaced_solver(&cmd.children, inner) {
            return Some(found);
        }
    }
    None
}

/// The command that starts on `line`, with the solver block it sits in.
pub(crate) fn find_at_line(
    cmds: &[Command],
    line: usize,
    solver: Option<Block>,
) -> Option<(&Command, Option<Block>)> {
    for cmd in cmds {
        if cmd.line == line {
            return Some((cmd, solver));
        }
        let inner = inner_solver(cmd, solver);
        if let Some(found) = find_at_line(&cmd.children, line, inner) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
#[path = "script_sequence_tests.rs"]
mod tests;
