//! Splits GMAT mission script text into statements, tokens and `#Include`
//! lines. Every token keeps its byte range in the original text, so an edit
//! can change one token or one line and leave the rest of the file as it was.
//!
//! Rules: `%` starts a comment to the end of the line. `...` joins the next
//! line. A statement ends at `;` (a `;` inside `[ ]` is a matrix row). A line
//! break inside a statement is an error unless `...` came before it. Anything
//! the lexer cannot settle is a `SyntaxError`, and callers refuse the edit.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenKind {
    /// Identifier, number or other run of word bytes.
    Word,
    /// A single- or double-quoted string, quotes included.
    Quoted,
    /// One other character: punctuation or a bracket.
    Sym,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Token {
    pub(crate) kind: TokenKind,
    pub(crate) text: String,
    /// Byte offset of the first byte of the token.
    pub(crate) start: usize,
    /// Byte offset just after the token.
    pub(crate) end: usize,
}

impl Token {
    /// True for a word token with this exact text.
    pub(crate) fn is_word(&self, text: &str) -> bool {
        self.kind == TokenKind::Word && self.text == text
    }

    /// True for a punctuation token with this exact character.
    pub(crate) fn is_sym(&self, sym: char) -> bool {
        self.kind == TokenKind::Sym && self.text.chars().eq(std::iter::once(sym))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Statement {
    pub(crate) tokens: Vec<Token>,
    /// Byte offset of the first token.
    pub(crate) start: usize,
    /// Byte offset just after the closing `;`.
    pub(crate) end: usize,
    /// Byte offset of the closing `;`.
    pub(crate) semi: usize,
    /// Comments that sit between the statement's tokens, as byte ranges.
    pub(crate) comments: Vec<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IncludeLine {
    /// The file name as written in the directive.
    pub(crate) name: String,
    /// Byte offset of the `#`.
    pub(crate) start: usize,
    /// Byte offset of the end of the line (the line break is not included).
    pub(crate) end: usize,
    /// True when the directive comes before `BeginMissionSequence`.
    pub(crate) before_begin: bool,
}

/// A place where the script cannot be read. `line` is 1-based.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SyntaxError {
    pub(crate) line: usize,
    pub(crate) reason: &'static str,
}

/// A parsed mission script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Script {
    pub(crate) statements: Vec<Statement>,
    pub(crate) includes: Vec<IncludeLine>,
    /// Index in `statements` of `BeginMissionSequence`, if the script has one.
    pub(crate) begin: Option<usize>,
    /// Byte offset where each line starts. The first entry is 0.
    line_starts: Vec<usize>,
}

impl Script {
    /// Parses script text. Returns the first place that cannot be read.
    pub(crate) fn parse(text: &str) -> Result<Self, SyntaxError> {
        Lexer::new(text).run()
    }

    /// Number of tokens in all statements.
    pub(crate) fn token_count(&self) -> usize {
        self.statements.iter().map(|stmt| stmt.tokens.len()).sum()
    }

    /// Number of statements before `BeginMissionSequence` (all of them if there is none).
    pub(crate) fn header_len(&self) -> usize {
        self.begin.unwrap_or(self.statements.len())
    }

    /// The 1-based line that holds `offset`.
    pub(crate) fn line_of(&self, offset: usize) -> usize {
        line_of(&self.line_starts, offset)
    }

    /// The byte offset where the line holding `offset` starts.
    pub(crate) fn line_start_of(&self, offset: usize) -> usize {
        self.line_starts[self.line_of(offset) - 1]
    }
}

/// The 1-based line that holds `offset`, given the line start table.
pub(crate) fn line_of(line_starts: &[usize], offset: usize) -> usize {
    line_starts.partition_point(|&start| start <= offset)
}

/// Mutable state while the text is read from start to end.
struct Lexer<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
    pending: Vec<Token>,
    pending_start: usize,
    pending_comments: Vec<(usize, usize)>,
    /// Open brackets, with the byte offset of each.
    open: Vec<(u8, usize)>,
    statements: Vec<Statement>,
    includes: Vec<IncludeLine>,
    begin: Option<usize>,
    line_starts: Vec<usize>,
}

impl<'a> Lexer<'a> {
    fn new(text: &'a str) -> Self {
        let bytes = text.as_bytes();
        let mut line_starts = vec![0];
        for (index, &byte) in bytes.iter().enumerate() {
            if byte == b'\n' {
                line_starts.push(index + 1);
            }
        }
        // A UTF-8 byte order mark is kept in the file but is not part of the first word.
        let pos = if text.starts_with(BYTE_ORDER_MARK) {
            BYTE_ORDER_MARK.len()
        } else {
            0
        };
        Self {
            text,
            bytes,
            pos,
            pending: Vec::new(),
            pending_start: 0,
            pending_comments: Vec::new(),
            open: Vec::new(),
            statements: Vec::new(),
            includes: Vec::new(),
            begin: None,
            line_starts,
        }
    }

    fn run(mut self) -> Result<Script, SyntaxError> {
        while self.pos < self.bytes.len() {
            let byte = self.bytes[self.pos];
            match byte {
                b' ' | b'\t' => self.pos += 1,
                b'\n' => {
                    self.end_line()?;
                    self.pos += 1;
                }
                b'\r' => {
                    self.end_line()?;
                    self.pos += 1;
                    self.pos += usize::from(self.bytes.get(self.pos) == Some(&b'\n'));
                }
                b'%' => self.comment(),
                b'\'' | b'"' => self.quoted()?,
                b';' => self.semicolon()?,
                b'#' => self.directive()?,
                b'.' if self.bytes[self.pos..].starts_with(b"...") => self.continuation(),
                b'(' | b'[' | b'{' => {
                    self.open.push((byte, self.pos));
                    self.push_sym(self.pos);
                }
                b')' | b']' | b'}' => self.close(byte)?,
                _ if is_word_byte(byte) => self.word(),
                _ if byte < 0x20 || byte == 0x7f => {
                    return Err(self.error_at(self.pos, "control character in the script"));
                }
                _ => self.push_sym(self.pos),
            }
        }
        self.end_line()?;
        if let Some(&(_, at)) = self.open.last() {
            return Err(self.error_at(at, "a bracket is not closed"));
        }
        Ok(Script {
            statements: self.statements,
            includes: self.includes,
            begin: self.begin,
            line_starts: self.line_starts,
        })
    }

    fn error_at(&self, at: usize, reason: &'static str) -> SyntaxError {
        SyntaxError {
            line: line_of(&self.line_starts, at),
            reason,
        }
    }

    /// Byte offset of the line break (or the end of the text) that closes the line at `from`.
    fn line_end(&self, from: usize) -> usize {
        self.bytes[from..]
            .iter()
            .position(|&byte| byte == b'\n' || byte == b'\r')
            .map_or(self.bytes.len(), |offset| from + offset)
    }

    fn push(&mut self, kind: TokenKind, start: usize, end: usize) {
        if self.pending.is_empty() {
            self.pending_start = start;
        }
        self.pending.push(Token {
            kind,
            text: self.text[start..end].to_string(),
            start,
            end,
        });
    }

    fn push_sym(&mut self, at: usize) {
        self.push(TokenKind::Sym, at, at + 1);
        self.pos = at + 1;
    }

    /// Called at a line break. GMAT ends a statement at the line break when it has no
    /// `;`. A line break inside brackets is an error, and `...` joins lines instead.
    fn end_line(&mut self) -> Result<(), SyntaxError> {
        if self.pending.is_empty() {
            return Ok(());
        }
        if let Some(&(_, open_at)) = self.open.last() {
            return Err(self.error_at(
                open_at,
                "a bracket is not closed before the end of the line",
            ));
        }
        let at = self.pos;
        self.finish_statement(at, at);
        Ok(())
    }

    /// Ends the pending statement. `end` is its last byte plus one, and `semi` is where it ends.
    fn finish_statement(&mut self, end: usize, semi: usize) {
        if self.pending.is_empty() {
            return;
        }
        let tokens = std::mem::take(&mut self.pending);
        let comments = std::mem::take(&mut self.pending_comments);
        let index = self.statements.len();
        if self.begin.is_none() && tokens.len() == 1 && tokens[0].is_word("BeginMissionSequence") {
            self.begin = Some(index);
        }
        self.statements.push(Statement {
            tokens,
            start: self.pending_start,
            end,
            semi,
            comments,
        });
    }

    fn comment(&mut self) {
        let end = self.line_end(self.pos);
        if !self.pending.is_empty() {
            self.pending_comments.push((self.pos, end));
        }
        self.pos = end;
    }

    fn quoted(&mut self) -> Result<(), SyntaxError> {
        let quote = self.bytes[self.pos];
        let start = self.pos;
        let mut end = start + 1;
        while end < self.bytes.len()
            && self.bytes[end] != quote
            && self.bytes[end] != b'\n'
            && self.bytes[end] != b'\r'
        {
            end += 1;
        }
        if end >= self.bytes.len() || self.bytes[end] != quote {
            return Err(self.error_at(start, "a quoted string is not closed on its line"));
        }
        self.push(TokenKind::Quoted, start, end + 1);
        self.pos = end + 1;
        Ok(())
    }

    fn semicolon(&mut self) -> Result<(), SyntaxError> {
        let at = self.pos;
        if self.open.last().is_some_and(|&(open, _)| open == b'[') {
            // A matrix row separator inside `[ ]`.
            self.push_sym(at);
            return Ok(());
        }
        if let Some(&(_, open_at)) = self.open.last() {
            return Err(self.error_at(open_at, "a bracket is not closed before ';'"));
        }
        self.pos = at + 1;
        self.finish_statement(at + 1, at);
        Ok(())
    }

    fn close(&mut self, byte: u8) -> Result<(), SyntaxError> {
        let expected = match byte {
            b')' => b'(',
            b']' => b'[',
            _ => b'{',
        };
        let top = self.open.last().map(|&(open, _)| open);
        if top != Some(expected) {
            return Err(self.error_at(self.pos, "a closing bracket has no match"));
        }
        self.open.pop();
        self.push_sym(self.pos);
        Ok(())
    }

    fn word(&mut self) {
        let start = self.pos;
        let mut end = start;
        while end < self.bytes.len() && is_word_byte(self.bytes[end]) {
            end += 1;
        }
        self.push(TokenKind::Word, start, end);
        self.pos = end;
    }

    /// `...` joins the next line. Spaces and a comment may follow it.
    fn continuation(&mut self) {
        self.pos += 3;
        while matches!(self.bytes.get(self.pos), Some(b' ' | b'\t')) {
            self.pos += 1;
        }
        if self.bytes.get(self.pos) == Some(&b'%') {
            self.comment();
        }
        if self.bytes.get(self.pos) == Some(&b'\r') {
            self.pos += 1;
        }
        if self.bytes.get(self.pos) == Some(&b'\n') {
            self.pos += 1;
        }
    }

    fn directive(&mut self) -> Result<(), SyntaxError> {
        let at = self.pos;
        if !self.pending.is_empty() {
            return Err(self.error_at(at, "#Include must start on its own line"));
        }
        if !starts_with_ci(&self.bytes[at + 1..], b"include") {
            return Err(self.error_at(at, "unknown '#' directive"));
        }
        let end = self.line_end(at);
        let Some(name) = include_name(&self.text[at + "#include".len()..end]) else {
            return Err(self.error_at(at, "the #Include file name cannot be read"));
        };
        self.includes.push(IncludeLine {
            name,
            start: at,
            end,
            before_begin: self.begin.is_none(),
        });
        self.pos = end;
        Ok(())
    }
}

const BYTE_ORDER_MARK: &str = "\u{feff}";

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

fn starts_with_ci(bytes: &[u8], pattern: &[u8]) -> bool {
    bytes.len() >= pattern.len() && bytes[..pattern.len()].eq_ignore_ascii_case(pattern)
}

/// Reads the file name after `#Include`: a quoted name, or the first word.
fn include_name(rest: &str) -> Option<String> {
    let rest = rest.trim();
    let first = rest.chars().next()?;
    if first == '\'' || first == '"' {
        let inner = &rest[1..];
        let name = &inner[..inner.find(first)?];
        return (!name.is_empty()).then(|| name.to_string());
    }
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let name = &rest[..end];
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(test)]
#[path = "script_lex_tests.rs"]
mod tests;
