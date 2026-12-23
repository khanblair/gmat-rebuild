//! Fields for `NonlinearConstraint`: a relation `Left Operator Right`, either bare or as the
//! argument of a call, such as `NonlinearConstraint Yukon1(G<=8);`.

use super::super::FieldSpan;
use super::{call_spans, key_value_spans, next_brace, split_ranges, trim_span};

/// Splits the constraint so the operator is a field of its own.
pub(super) fn parse_constraint(statement: &str, body: (usize, &str)) -> Vec<FieldSpan> {
    let call = call_spans(statement, body.0);
    let expression = match &call {
        Some(call) => split_ranges(statement, call.args.0, call.args.1, ',')
            .first()
            .copied(),
        None => trim_span(statement, body.0, statement.len()),
    };
    let Some((start, end)) = expression else {
        return Vec::new();
    };
    let Some((op_start, op_end)) = top_relation(statement, start, end) else {
        return Vec::new();
    };
    let (Some(left), Some(right)) = (
        trim_span(statement, start, op_start),
        trim_span(statement, op_end, end),
    ) else {
        return Vec::new();
    };
    let mut fields = Vec::new();
    if let Some(call) = &call {
        fields.push(named("Solver", call.name));
    }
    fields.push(named("Left", left));
    fields.push(named("Operator", (op_start, op_end)));
    fields.push(named("Right", right));
    if let Some(call) = &call {
        // Options may sit inside the call, or after it.
        let inside = next_brace(&statement[..call.args.1], call.args.0);
        if let Some(brace) = inside.or_else(|| next_brace(statement, call.args.1)) {
            fields.extend(key_value_spans(statement, brace.0 + 1, brace.1));
        }
    }
    fields
}

fn named(name: &str, (start, end): (usize, usize)) -> FieldSpan {
    FieldSpan {
        name: name.to_owned(),
        start,
        end,
    }
}

/// The first relational operator (`<=`, `>=`, `<`, `>` or `=`) outside brackets and quotes.
fn top_relation(statement: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    let bytes = statement.as_bytes();
    let mut depth = 0usize;
    let mut quote = false;
    for index in start..end {
        match bytes[index] {
            b'\'' => quote = !quote,
            _ if quote => {}
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b'<' | b'>' | b'=' if depth == 0 => {
                let len = if bytes[index] != b'=' && bytes.get(index + 1) == Some(&b'=') {
                    2
                } else {
                    1
                };
                return Some((index, index + len));
            }
            _ => {}
        }
    }
    None
}
