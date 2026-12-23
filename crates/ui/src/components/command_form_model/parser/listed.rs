//! Fields for the commands whose GMAT panel has them: plot, list and option commands, file thrust,
//! estimation runs, `Set`, and the function-call statements.

use super::super::FieldSpan;
use super::super::scan::code_end;
use super::{
    call_spans, command_body, key_value_spans, matching_delimiter, next_brace, skip_space,
    split_ranges, top_level_equals, trim_span, word_span,
};

const KEYWORD_COMMANDS: [&str; 15] = [
    "write",
    "beginfilethrust",
    "endfilethrust",
    "clearplot",
    "markpoint",
    "penup",
    "pendown",
    "updatedynamicdata",
    "commandecho",
    "global",
    "findevents",
    "runsimulator",
    "runestimator",
    "runsmoother",
    "set",
];

const FUNCTION_CALLS: [&str; 3] = [
    "callgmatfunction",
    "callmatlabfunction",
    "callpythonfunction",
];

/// Fields for a command handled here. `None` means the command type is not handled here.
/// An empty list means the statement does not match the form, so the whole statement box is used.
pub(super) fn parse_listed(command_type: &str, statement: &str) -> Option<Vec<FieldSpan>> {
    let key = command_type.to_ascii_lowercase();
    if FUNCTION_CALLS.contains(&key.as_str()) {
        return Some(parse_function_call(statement));
    }
    if !KEYWORD_COMMANDS.contains(&key.as_str()) {
        return None;
    }
    let Some((start, _)) = command_body(command_type, statement) else {
        return Some(Vec::new());
    };
    Some(parse_keyword_command(&key, statement, start))
}

fn parse_keyword_command(key: &str, statement: &str, start: usize) -> Vec<FieldSpan> {
    match key {
        "write" => parse_write(statement, start),
        "beginfilethrust" | "endfilethrust" => parse_file_thrust(statement, start),
        "clearplot" | "markpoint" | "penup" | "pendown" => parse_list(statement, start, "Plots"),
        "updatedynamicdata" => parse_list(statement, start, "Dynamic display"),
        "global" => parse_list(statement, start, "Objects"),
        "commandecho" => parse_word_options(statement, start, "Echo"),
        "findevents" => parse_word_options(statement, start, "Event locator"),
        "runsimulator" => parse_word_options(statement, start, "Simulator"),
        "runestimator" => parse_word_options(statement, start, "Estimator"),
        "runsmoother" => parse_word_options(statement, start, "Smoother"),
        "set" => parse_set(statement, start),
        _ => Vec::new(),
    }
}

/// The end of the clause that starts at `start`: the first `;` or `%` outside quotes, or the end of
/// the text. A `%` starts a comment, which stays out of every field.
fn clause_end(statement: &str, start: usize) -> usize {
    start + code_end(&statement[start..])
}

fn brace_in(statement: &str, start: usize, end: usize) -> Option<usize> {
    statement[start..end].find('{').map(|offset| start + offset)
}

fn named(name: &str, (start, end): (usize, usize)) -> FieldSpan {
    FieldSpan {
        name: name.to_owned(),
        start,
        end,
    }
}

/// `Write Objects { Option = value, ... };`
fn parse_write(statement: &str, start: usize) -> Vec<FieldSpan> {
    let end = clause_end(statement, start);
    let brace = brace_in(statement, start, end);
    let mut fields: Vec<FieldSpan> = trim_span(statement, start, brace.unwrap_or(end))
        .map(|range| named("Objects", range))
        .into_iter()
        .collect();
    if let Some(open) = brace
        && let Some((_, close)) = next_brace(statement, open)
    {
        fields.extend(key_value_spans(statement, open + 1, close));
    }
    fields
}

/// `BeginFileThrust History(Spacecraft);` and `EndFileThrust History(Spacecraft);`
fn parse_file_thrust(statement: &str, start: usize) -> Vec<FieldSpan> {
    let Some(call) = call_spans(statement, start) else {
        return Vec::new();
    };
    let args = split_ranges(statement, call.args.0, call.args.1, ',');
    if args.len() != 1 {
        return Vec::new();
    }
    vec![
        named("Thrust history", call.name),
        named("Spacecraft", args[0]),
    ]
}

/// A list of names with no options, such as `ClearPlot Plot1 Plot2;`.
fn parse_list(statement: &str, start: usize, name: &str) -> Vec<FieldSpan> {
    let end = clause_end(statement, start);
    if brace_in(statement, start, end).is_some() {
        return Vec::new();
    }
    trim_span(statement, start, end)
        .map(|range| named(name, range))
        .into_iter()
        .collect()
}

/// A first word, then optional `{ key = value }` options, such as
/// `RunEstimator BLS {SolveMode = RunInitialGuess};`.
fn parse_word_options(statement: &str, start: usize, name: &str) -> Vec<FieldSpan> {
    let end = clause_end(statement, start);
    let Some(word) = word_span(statement, start) else {
        return Vec::new();
    };
    if word.1 > end {
        return Vec::new();
    }
    let mut fields = vec![named(name, word)];
    let rest = skip_space(statement, word.1);
    if rest >= end {
        return fields;
    }
    let Some(brace) = next_brace(statement, rest).filter(|brace| brace.0 == rest) else {
        return Vec::new();
    };
    if trim_span(statement, brace.1 + 1, end).is_some() {
        return Vec::new();
    }
    fields.extend(key_value_spans(statement, brace.0 + 1, brace.1));
    fields
}

/// `Set Object Value`, such as `Set sc tvhf`.
fn parse_set(statement: &str, start: usize) -> Vec<FieldSpan> {
    let end = clause_end(statement, start);
    let Some(object) = word_span(statement, start) else {
        return Vec::new();
    };
    if object.1 > end {
        return Vec::new();
    }
    let Some(value) = trim_span(statement, object.1, end) else {
        return Vec::new();
    };
    vec![named("Object", object), named("Value", value)]
}

/// `[out1, out2] = Name(in1, in2);`, or `Name(in1, in2);` when there are no outputs.
fn parse_function_call(statement: &str) -> Vec<FieldSpan> {
    let mut fields = Vec::new();
    let mut cursor = skip_space(statement, 0);
    if statement[cursor..].starts_with('[') {
        let end = clause_end(statement, cursor);
        let Some(close) = matching_delimiter(statement, cursor, '[', ']') else {
            return Vec::new();
        };
        if close >= end {
            return Vec::new();
        }
        if let Some(outputs) = trim_span(statement, cursor + 1, close) {
            fields.push(named("Outputs", outputs));
        }
        let Some((equals, _)) = top_level_equals(statement, close + 1, end) else {
            return Vec::new();
        };
        cursor = equals + 1;
    }
    let Some(call) = call_spans(statement, cursor) else {
        return Vec::new();
    };
    fields.push(named("Function", call.name));
    if let Some(inputs) = trim_span(statement, call.args.0, call.args.1) {
        fields.push(named("Inputs", inputs));
    }
    fields
}
