//! Text checks for command statements: where the code of a statement ends, and whether a value is
//! safe to write into it.

const LINE_BREAK: &str = "A value cannot contain a line break.";
const SEMICOLON: &str = "A ';' outside quotes would end the command early.";
const COMMENT: &str = "A '%' outside quotes would start a comment and hide the rest.";
const QUOTES: &str = "Quotes do not balance.";
const BRACKETS: &str = "Brackets and braces do not balance.";

/// The byte offset where the code of a statement ends: the first `;` or `%` outside quotes, or
/// the end of the text. Everything after it is a comment or the terminator.
pub(super) fn code_end(statement: &str) -> usize {
    let mut quote = false;
    for (index, ch) in statement.char_indices() {
        match ch {
            '\'' => quote = !quote,
            ';' | '%' if !quote => return index,
            _ => {}
        }
    }
    statement.len()
}

/// Why `value` cannot be written into a statement, or `None` when it is safe.
///
/// A field value must stay inside its field: no `;`, `%`, line break, unbalanced quote, or
/// unbalanced bracket or brace outside quotes. A whole statement may also end with `;` or a `%`
/// comment, and may span lines.
pub(super) fn value_problem(value: &str, whole_statement: bool) -> Option<&'static str> {
    if !whole_statement && value.chars().any(|ch| matches!(ch, '\n' | '\r')) {
        return Some(LINE_BREAK);
    }
    let mut quote = false;
    let mut closers: Vec<char> = Vec::new();
    let mut semicolon: Option<usize> = None;
    for (index, ch) in value.char_indices() {
        match ch {
            '\'' => quote = !quote,
            _ if quote => {}
            ';' if whole_statement => {
                semicolon.get_or_insert(index);
            }
            ';' => return Some(SEMICOLON),
            '%' if whole_statement => break,
            '%' => return Some(COMMENT),
            '(' => closers.push(')'),
            '[' => closers.push(']'),
            '{' => closers.push('}'),
            ')' | ']' | '}' if closers.pop() != Some(ch) => return Some(BRACKETS),
            _ => {}
        }
    }
    if quote {
        return Some(QUOTES);
    }
    if !closers.is_empty() {
        return Some(BRACKETS);
    }
    match semicolon {
        Some(index) if !value[index + 1..].trim().is_empty() => Some(SEMICOLON),
        _ => None,
    }
}
