//! Unit tests for the script lexer.

use super::*;

fn parse(text: &str) -> Script {
    Script::parse(text).expect("script should parse")
}

fn words(stmt: &Statement) -> Vec<String> {
    stmt.tokens.iter().map(|token| token.text.clone()).collect()
}

#[test]
fn spans_point_at_the_original_bytes() {
    let text = "Create Spacecraft Sat;\r\n  Sat.X = 'a;b'; % note\r\nBeginMissionSequence;\r\n";
    let script = parse(text);
    assert_eq!(script.statements.len(), 3);
    assert_eq!(script.begin, Some(2));
    let first = &script.statements[0];
    assert_eq!(&text[first.start..first.end], "Create Spacecraft Sat;");
    let second = &script.statements[1];
    assert_eq!(&text[second.start..second.end], "Sat.X = 'a;b';");
    assert_eq!(second.tokens[4].text, "'a;b'");
    assert_eq!(script.line_of(second.start), 2);
    assert_eq!(script.header_len(), 2);
}

#[test]
fn a_byte_order_mark_is_not_part_of_the_first_word() {
    let text = "\u{feff}BeginMissionSequence;\nPropagate;\n";
    let script = parse(text);
    assert_eq!(
        script.begin,
        Some(0),
        "the mark must not hide BeginMissionSequence"
    );
    assert_eq!(words(&script.statements[0]), ["BeginMissionSequence"]);
    assert_eq!(script.statements[0].start, 3, "the mark stays in the file");
}

#[test]
fn comments_are_not_tokens() {
    let script = parse("% Create Spacecraft Ghost;\nCreate Spacecraft Sat; % trailing\n");
    assert_eq!(script.statements.len(), 1);
    assert_eq!(
        words(&script.statements[0]),
        ["Create", "Spacecraft", "Sat"]
    );
    assert!(script.statements[0].comments.is_empty());
}

#[test]
fn a_comment_inside_a_statement_is_recorded() {
    let text = "Sat.X = 1 ... % note\n 2;\n";
    let script = parse(text);
    let stmt = &script.statements[0];
    assert_eq!(words(stmt), ["Sat", ".", "X", "=", "1", "2"]);
    assert_eq!(
        stmt.comments.len(),
        1,
        "a comment inside the statement is kept"
    );
    // A line break ends a statement without `;`. The lone `;` after it has no statement.
    let script = parse("Sat.X = 1 % note\n;\n");
    assert_eq!(script.statements.len(), 1);
    assert_eq!(words(&script.statements[0]), ["Sat", ".", "X", "=", "1"]);
}

#[test]
fn continuation_joins_lines() {
    let text = "Create Spacecraft ...\n   Sat;\n";
    let script = parse(text);
    assert_eq!(script.statements.len(), 1);
    assert_eq!(
        words(&script.statements[0]),
        ["Create", "Spacecraft", "Sat"]
    );
    assert_eq!(
        &text[script.statements[0].start..script.statements[0].end],
        text.trim_end()
    );
}

#[test]
fn quotes_hide_semicolons_and_percent_signs() {
    let script = parse("Result.Filename = \"out;%1.txt\";\n");
    assert_eq!(script.statements.len(), 1);
    assert_eq!(script.statements[0].tokens[4].text, "\"out;%1.txt\"");
}

#[test]
fn matrix_rows_do_not_end_the_statement() {
    let script = parse("Sat.M = [1 0; 0 1];\n");
    assert_eq!(script.statements.len(), 1);
    assert!(script.statements[0].tokens.iter().any(|t| t.is_sym(';')));
}

#[test]
fn include_lines_are_listed_with_their_header_flag() {
    let script = parse(
        "#Include 'parts.script'\nCreate Spacecraft Sat;\nBeginMissionSequence;\n#include other.script\n",
    );
    assert_eq!(script.includes.len(), 2);
    assert_eq!(script.includes[0].name, "parts.script");
    assert!(script.includes[0].before_begin);
    assert_eq!(script.includes[1].name, "other.script");
    assert!(!script.includes[1].before_begin);
}

#[test]
fn hostile_input_is_refused_with_a_line() {
    let cases = [
        (
            "Sat.X = 'open;\n",
            1,
            "a quoted string is not closed on its line",
        ),
        (
            "Sat.X = [1 2;\n",
            1,
            "a bracket is not closed before the end of the line",
        ),
        ("Sat.X = (1;\n", 1, "a bracket is not closed before ';'"),
        ("Sat.X = 1);\n", 1, "a closing bracket has no match"),
        (
            "Create Spacecraft Sat;\n\u{1}\n",
            2,
            "control character in the script",
        ),
        (
            "Create Spacecraft #Include 'x';\n",
            1,
            "#Include must start on its own line",
        ),
        ("#Include\n", 1, "the #Include file name cannot be read"),
        ("#define X\n", 1, "unknown '#' directive"),
    ];
    for (text, line, reason) in cases {
        assert_eq!(
            Script::parse(text),
            Err(SyntaxError { line, reason }),
            "input: {text:?}"
        );
    }
}

#[test]
fn a_statement_without_semicolon_ends_at_the_line_break_or_the_text_end() {
    let script = parse("Create Spacecraft Sat\nCreate Spacecraft Two");
    assert_eq!(script.statements.len(), 2);
    let first = &script.statements[0];
    assert_eq!(
        first.semi, first.end,
        "no ';' means the statement ends at the break"
    );
}
