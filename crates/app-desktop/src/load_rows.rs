//! The Messages rows of a load error. The engine sends one text: its start-up lines, then each
//! error with the script line it quotes. The start-up lines become information rows and each
//! error its own row with its line. No text is left out, only blank lines and rules.

use app_core::runs::RunRecord;
use ui::components::{EngineMessage, MessageLevel};

/// Most start-up rows of one load error. Later ones share the last row, so they never push the
/// errors out of the list.
const MAX_PREAMBLE_ROWS: usize = 40;

/// Adds the start-up rows of every load error, then their error rows, which is the order the
/// engine wrote them in.
pub(crate) fn push_load_errors(out: &mut Vec<EngineMessage>, record: &RunRecord) {
    let mut preamble = Vec::new();
    let mut errors = Vec::new();
    for error in &record.load_errors {
        let (before, blocks) = split(&error.message);
        preamble.extend(before);
        let lines: Vec<usize> = error.lines.iter().map(|&line| line as usize).collect();
        push_blocks(&mut errors, blocks, &lines);
    }
    if preamble.len() > MAX_PREAMBLE_ROWS {
        let rest = preamble.split_off(MAX_PREAMBLE_ROWS - 1).join("\n");
        preamble.push(rest);
    }
    out.extend(preamble.into_iter().map(|text| EngineMessage {
        level: preamble_level(&text),
        text,
        line: None,
        time: None,
    }));
    out.extend(errors);
}

/// Engine text as it is shown: without the `**** ERROR ****` banner and the interpreter's class
/// name, which the error's own mark already says. The sentence that follows is kept.
pub(crate) fn without_banner(text: &str) -> String {
    text.replace("**** ERROR **** Interpreter Exception:", "**** ERROR ****")
        .replace("**** ERROR **** ", "")
        .replace("**** ERROR ****", "")
}

fn preamble_level(text: &str) -> MessageLevel {
    if text.contains("WARNING") {
        MessageLevel::Warning
    } else {
        MessageLevel::Info
    }
}

fn starts_error(line: &str) -> bool {
    let upper = line.to_ascii_uppercase();
    upper.contains("**** ERROR") || upper.contains("EXCEPTION") || upper.starts_with("ERROR")
}

/// The lines before the first error, and each error with the lines that go with it. A text
/// with no line that says it is an error gives its last line as the error.
fn split(message: &str) -> (Vec<String>, Vec<String>) {
    let mut before = Vec::new();
    let mut blocks: Vec<String> = Vec::new();
    let kept = message
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.trim().chars().all(|c| c == '='));
    for line in kept {
        if starts_error(line.trim_start()) {
            blocks.push(line.to_owned());
        } else if let Some(block) = blocks.last_mut() {
            block.push('\n');
            block.push_str(line);
        } else {
            before.push(line.to_owned());
        }
    }
    if blocks.is_empty() {
        blocks.push(before.pop().unwrap_or_else(|| message.to_owned()));
    }
    (before, blocks)
}

/// The script line a block quotes, as GMAT writes it: `"  15: GMAT ...`.
fn quoted_line(block: &str) -> Option<usize> {
    block.lines().find_map(|line| {
        let (number, _) = line.trim_start().strip_prefix('"')?.split_once(':')?;
        number.trim().parse().ok()
    })
}

/// One row for each block and the line it quotes. Lines that no block quotes go to the first
/// block without one, one row for each, so every named line keeps its link.
fn push_blocks(out: &mut Vec<EngineMessage>, blocks: Vec<String>, lines: &[usize]) {
    let quoted: Vec<Option<usize>> = blocks
        .iter()
        .map(|block| quoted_line(block).filter(|line| lines.contains(line)))
        .collect();
    let mut spare: Vec<usize> = lines
        .iter()
        .copied()
        .filter(|line| !quoted.contains(&Some(*line)))
        .collect();
    let taker = quoted.iter().position(Option::is_none).unwrap_or(0);
    for (index, (block, own)) in blocks.into_iter().zip(quoted).enumerate() {
        let mut named: Vec<Option<usize>> = own.map(Some).into_iter().collect();
        if index == taker {
            named.extend(spare.drain(..).map(Some));
        }
        if named.is_empty() {
            named.push(None);
        }
        out.extend(named.into_iter().map(|line| EngineMessage {
            level: MessageLevel::Error,
            text: without_banner(&block).trim().to_owned(),
            line,
            time: None,
        }));
    }
}

#[cfg(test)]
mod tests {
    use app_core::runs::RunRecord;
    use engine_protocol::LoadErrorFrame;
    use ui::components::{EngineMessage, MessageLevel};

    use super::push_load_errors;

    fn rows(message: &str, lines: &[u32]) -> Vec<EngineMessage> {
        let mut record = RunRecord::queued(
            "1".to_owned(),
            "a.script".to_owned(),
            String::new(),
            String::new(),
        );
        record.load_errors = vec![LoadErrorFrame {
            message: message.to_owned(),
            lines: lines.to_vec(),
        }];
        let mut out = Vec::new();
        push_load_errors(&mut out, &record);
        out
    }

    #[test]
    fn start_up_lines_are_information_and_the_error_is_one_row() {
        let text = "Moderator is creating core engine...\n\nSetting nutation file\n\
                    Hardware Exception Thrown: Fuel volume exceeds tank capacity\n";
        let out = rows(text, &[]);
        let shown: Vec<(MessageLevel, &str)> = out
            .iter()
            .map(|row| (row.level, row.text.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                (MessageLevel::Info, "Moderator is creating core engine..."),
                (MessageLevel::Info, "Setting nutation file"),
                (
                    MessageLevel::Error,
                    "Hardware Exception Thrown: Fuel volume exceeds tank capacity"
                ),
            ]
        );
    }

    #[test]
    fn only_the_banner_is_left_out() {
        let text = "**** ERROR **** Interpreter Exception: a.script: \
                    **** ERROR **** SpaceObject Exception Thrown: bad state";
        assert_eq!(
            super::without_banner(text).trim(),
            "a.script: SpaceObject Exception Thrown: bad state"
        );
    }

    #[test]
    fn each_error_keeps_the_line_it_quotes() {
        let text = "**** ERROR **** Interpreter Exception: first in line:\n   \"  4: A;\"\n\n\
                    **** ERROR **** Interpreter Exception: second in line:\n   \"  9: B;\"\n\
                    ========================================";
        let out = rows(text, &[4, 9]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].line, Some(4));
        assert!(out[0].text.starts_with("first in line:") && out[0].text.contains("4: A;"));
        assert_eq!(out[1].line, Some(9));
        assert!(out[1].text.contains("second"));
    }

    #[test]
    fn a_long_start_up_text_is_bounded_and_loses_nothing() {
        let start: Vec<String> = (0..100).map(|i| format!("line {i}")).collect();
        let out = rows(&format!("{}\nan Exception", start.join("\n")), &[]);
        assert_eq!(out.len(), 41);
        assert!(
            out[39].text.ends_with("line 99"),
            "the rest of the start-up text"
        );
        assert_eq!(out[40].level, MessageLevel::Error);
    }
}
