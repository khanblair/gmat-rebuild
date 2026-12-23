use super::FieldSpan;

pub(super) fn parse_fields(command_type: &str, statement: &str) -> Vec<FieldSpan> {
    if command_type.eq_ignore_ascii_case("Assignment") {
        return parse_assignment(statement);
    }
    let Some(body) = command_body(command_type, statement) else {
        return Vec::new();
    };
    match command_type.to_ascii_lowercase().as_str() {
        "propagate" => parse_motion(statement, body, "Propagator", "Spacecraft", true),
        "maneuver" => parse_motion(statement, body, "Burn", "Spacecraft", false),
        "beginfiniteburn" | "endfiniteburn" => {
            parse_motion(statement, body, "Finite burn", "Spacecraft", false)
        }
        "target" | "optimize" => parse_solver(statement, body, command_type),
        "vary" => parse_solver_sequence(statement, body, "Variable", "Initial value"),
        "achieve" => parse_solver_sequence(statement, body, "Goal", "Value"),
        "minimize" => parse_call_fields(statement, body, "Optimizer", "Objective"),
        "nonlinearconstraint" => parse_solver_sequence(statement, body, "Left", "Right"),
        "report" => parse_report(statement, body),
        "toggle" => parse_toggle(statement, body),
        "if" => parse_condition(statement, body, "Condition"),
        "for" => parse_for(statement, body),
        "while" => parse_condition(statement, body, "Condition"),
        _ => Vec::new(),
    }
}

fn command_body<'a>(command_type: &str, statement: &'a str) -> Option<(usize, &'a str)> {
    let start = statement.find(|ch: char| !ch.is_whitespace())?;
    let keyword_end = start + command_type.len();
    let keyword = statement.get(start..keyword_end)?;
    if !keyword.eq_ignore_ascii_case(command_type) {
        return None;
    }
    let next = statement[keyword_end..].chars().next();
    if next.is_some_and(|ch| ch.is_alphanumeric() || ch == '_') {
        return None;
    }
    let body_start = skip_label(statement, keyword_end);
    Some((body_start, &statement[body_start..]))
}

fn skip_label(statement: &str, start: usize) -> usize {
    let mut cursor = skip_space(statement, start);
    if statement[cursor..].starts_with('\'') {
        cursor += 1;
        while cursor < statement.len() {
            let ch = statement[cursor..].chars().next().unwrap_or_default();
            cursor += ch.len_utf8();
            if ch == '\'' {
                break;
            }
        }
    }
    skip_space(statement, cursor)
}

fn parse_motion(
    statement: &str,
    body: (usize, &str),
    first_name: &str,
    second_name: &str,
    with_stop: bool,
) -> Vec<FieldSpan> {
    let Some(call) = call_spans(statement, body.0) else {
        return Vec::new();
    };
    let mut fields = vec![FieldSpan {
        name: first_name.to_owned(),
        start: call.name.0,
        end: call.name.1,
    }];
    // A Propagate may list several spacecraft: each gets its own field, numbered from the second.
    let args = split_ranges(statement, call.args.0, call.args.1, ',');
    for (index, (start, end)) in args.into_iter().enumerate() {
        let name = if index == 0 {
            second_name.to_owned()
        } else {
            format!("{second_name} {}", index + 1)
        };
        fields.push(FieldSpan { name, start, end });
    }
    if with_stop && let Some(brace) = next_brace(statement, call.args.1) {
        fields.push(FieldSpan {
            name: "Stop conditions".to_owned(),
            start: brace.0 + 1,
            end: brace.1,
        });
    }
    fields
}

fn parse_solver(statement: &str, body: (usize, &str), command_type: &str) -> Vec<FieldSpan> {
    let Some(word) = word_span(statement, body.0) else {
        return Vec::new();
    };
    let mut fields = vec![FieldSpan {
        name: if command_type.eq_ignore_ascii_case("Target") {
            "Targeter".to_owned()
        } else {
            "Optimizer".to_owned()
        },
        start: word.0,
        end: word.1,
    }];
    if let Some(brace) = next_brace(statement, word.1) {
        fields.extend(key_value_spans(statement, brace.0 + 1, brace.1));
    }
    fields
}

fn parse_solver_sequence(
    statement: &str,
    body: (usize, &str),
    first_name: &str,
    second_name: &str,
) -> Vec<FieldSpan> {
    let Some(call) = call_spans(statement, body.0) else {
        return Vec::new();
    };
    let mut fields = vec![FieldSpan {
        name: "Solver".to_owned(),
        start: call.name.0,
        end: call.name.1,
    }];
    let args = split_ranges(statement, call.args.0, call.args.1, ',');
    if let Some((start, end)) = args.first().copied() {
        if let Some((equals, _)) = top_level_equals(statement, start, end) {
            let Some(left) = trim_span(statement, start, equals) else {
                return fields;
            };
            let Some(right) = trim_span(statement, equals + 1, end) else {
                return fields;
            };
            fields.push(FieldSpan {
                name: first_name.to_owned(),
                start: left.0,
                end: left.1,
            });
            fields.push(FieldSpan {
                name: second_name.to_owned(),
                start: right.0,
                end: right.1,
            });
        } else {
            fields.push(FieldSpan {
                name: first_name.to_owned(),
                start,
                end,
            });
        }
    }
    // GMAT writes the options inside the call, as in `DC(X.Y = 1, {Tolerance = 0.1})`.
    // A brace after the call is also accepted.
    let inside = next_brace(&statement[..call.args.1], call.args.0);
    if let Some(brace) = inside.or_else(|| next_brace(statement, call.args.1)) {
        fields.extend(key_value_spans(statement, brace.0 + 1, brace.1));
    }
    fields
}

fn parse_call_fields(
    statement: &str,
    body: (usize, &str),
    first_name: &str,
    second_name: &str,
) -> Vec<FieldSpan> {
    let Some(call) = call_spans(statement, body.0) else {
        return parse_solver(statement, body, "Optimize");
    };
    let mut fields = vec![FieldSpan {
        name: first_name.to_owned(),
        start: call.name.0,
        end: call.name.1,
    }];
    if let Some((start, end)) = split_ranges(statement, call.args.0, call.args.1, ',').first() {
        fields.push(FieldSpan {
            name: second_name.to_owned(),
            start: *start,
            end: *end,
        });
    }
    fields
}

fn parse_report(statement: &str, body: (usize, &str)) -> Vec<FieldSpan> {
    let Some(file) = word_span(statement, body.0) else {
        return Vec::new();
    };
    let mut fields = vec![FieldSpan {
        name: "Report file".to_owned(),
        start: file.0,
        end: file.1,
    }];
    let rest = skip_space(statement, file.1);
    let end = statement[rest..]
        .find(';')
        .map_or(statement.len(), |offset| rest + offset);
    if let Some((start, end)) = trim_span(statement, rest, end) {
        fields.push(FieldSpan {
            name: "Parameters".to_owned(),
            start,
            end,
        });
    }
    fields
}

fn parse_toggle(statement: &str, body: (usize, &str)) -> Vec<FieldSpan> {
    let end = statement[body.0..]
        .find(';')
        .map_or(statement.len(), |offset| body.0 + offset);
    let Some(last) = word_before(statement, body.0, end) else {
        return Vec::new();
    };
    let Some(targets) = trim_span(statement, body.0, last.0) else {
        return Vec::new();
    };
    vec![
        FieldSpan {
            name: "Plots".to_owned(),
            start: targets.0,
            end: targets.1,
        },
        FieldSpan {
            name: "Enabled".to_owned(),
            start: last.0,
            end: last.1,
        },
    ]
}

fn parse_assignment(statement: &str) -> Vec<FieldSpan> {
    let end = statement.rfind(';').unwrap_or(statement.len());
    let Some((equals, _)) = top_level_equals(statement, 0, end) else {
        return Vec::new();
    };
    let Some(lhs) = trim_span(statement, 0, equals) else {
        return Vec::new();
    };
    let Some(rhs) = trim_span(statement, equals + 1, end) else {
        return Vec::new();
    };
    vec![
        FieldSpan {
            name: "Target".to_owned(),
            start: lhs.0,
            end: lhs.1,
        },
        FieldSpan {
            name: "Expression".to_owned(),
            start: rhs.0,
            end: rhs.1,
        },
    ]
}

fn parse_condition(statement: &str, body: (usize, &str), name: &str) -> Vec<FieldSpan> {
    let end = statement[body.0..]
        .find(';')
        .map_or(statement.len(), |offset| body.0 + offset);
    trim_span(statement, body.0, end)
        .map(|(start, end)| FieldSpan {
            name: name.to_owned(),
            start,
            end,
        })
        .into_iter()
        .collect()
}

fn parse_for(statement: &str, body: (usize, &str)) -> Vec<FieldSpan> {
    let end = statement[body.0..]
        .find(';')
        .map_or(statement.len(), |offset| body.0 + offset);
    let Some((equals, _)) = top_level_equals(statement, body.0, end) else {
        return Vec::new();
    };
    let Some(index) = trim_span(statement, body.0, equals) else {
        return Vec::new();
    };
    let Some(range) = trim_span(statement, equals + 1, end) else {
        return Vec::new();
    };
    vec![
        FieldSpan {
            name: "Index".to_owned(),
            start: index.0,
            end: index.1,
        },
        FieldSpan {
            name: "Range".to_owned(),
            start: range.0,
            end: range.1,
        },
    ]
}

fn key_value_spans(statement: &str, start: usize, end: usize) -> Vec<FieldSpan> {
    split_ranges(statement, start, end, ',')
        .into_iter()
        .filter_map(|(item_start, item_end)| {
            let (equals, _) = top_level_equals(statement, item_start, item_end)?;
            let name = trim_span(statement, item_start, equals)?;
            let value = trim_span(statement, equals + 1, item_end)?;
            Some(FieldSpan {
                name: statement.get(name.0..name.1)?.to_owned(),
                start: value.0,
                end: value.1,
            })
        })
        .collect()
}

struct CallSpans {
    name: (usize, usize),
    args: (usize, usize),
}

fn call_spans(statement: &str, start: usize) -> Option<CallSpans> {
    let name = word_span(statement, start)?;
    let open = skip_space(statement, name.1);
    if statement[open..].chars().next()? != '(' {
        return None;
    }
    let close = matching_delimiter(statement, open, '(', ')')?;
    Some(CallSpans {
        name,
        args: (open + 1, close),
    })
}

fn next_brace(statement: &str, start: usize) -> Option<(usize, usize)> {
    let open = statement[start..].find('{').map(|offset| start + offset)?;
    let close = matching_delimiter(statement, open, '{', '}')?;
    Some((open, close))
}

fn matching_delimiter(statement: &str, open: usize, left: char, right: char) -> Option<usize> {
    let mut depth = 0usize;
    let mut quote = false;
    for (offset, ch) in statement[open..].char_indices() {
        if ch == '\'' {
            quote = !quote;
        } else if !quote && ch == left {
            depth += 1;
        } else if !quote && ch == right {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(open + offset);
            }
        }
    }
    None
}

fn split_ranges(statement: &str, start: usize, end: usize, delimiter: char) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut item_start = start;
    let mut depths = [0usize; 3];
    let mut quote = false;
    for (offset, ch) in statement[start..end].char_indices() {
        let position = start + offset;
        match ch {
            '\'' => quote = !quote,
            '(' if !quote => depths[0] += 1,
            ')' if !quote => depths[0] = depths[0].saturating_sub(1),
            '{' if !quote => depths[1] += 1,
            '}' if !quote => depths[1] = depths[1].saturating_sub(1),
            '[' if !quote => depths[2] += 1,
            ']' if !quote => depths[2] = depths[2].saturating_sub(1),
            _ => {}
        }
        if ch == delimiter && !quote && depths == [0, 0, 0] {
            if let Some(range) = trim_span(statement, item_start, position) {
                ranges.push(range);
            }
            item_start = position + ch.len_utf8();
        }
    }
    if let Some(range) = trim_span(statement, item_start, end) {
        ranges.push(range);
    }
    ranges
}

fn top_level_equals(statement: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    let mut depths = [0usize; 3];
    let mut quote = false;
    for (offset, ch) in statement[start..end].char_indices() {
        let position = start + offset;
        match ch {
            '\'' => quote = !quote,
            '(' if !quote => depths[0] += 1,
            ')' if !quote => depths[0] = depths[0].saturating_sub(1),
            '{' if !quote => depths[1] += 1,
            '}' if !quote => depths[1] = depths[1].saturating_sub(1),
            '[' if !quote => depths[2] += 1,
            ']' if !quote => depths[2] = depths[2].saturating_sub(1),
            '=' if !quote && depths == [0, 0, 0] => {
                return Some((position, position + ch.len_utf8()));
            }
            _ => {}
        }
    }
    None
}

fn word_span(statement: &str, start: usize) -> Option<(usize, usize)> {
    let start = skip_space(statement, start);
    let mut end = start;
    for ch in statement[start..].chars() {
        if ch.is_whitespace() || matches!(ch, ';' | '(' | ')' | '{' | '}' | ',') {
            break;
        }
        end += ch.len_utf8();
    }
    (end > start).then_some((start, end))
}

fn word_before(statement: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    let mut cursor = end;
    while cursor > start {
        let ch = statement[..cursor].chars().next_back()?;
        if !ch.is_whitespace() {
            break;
        }
        cursor -= ch.len_utf8();
    }
    let mut begin = cursor;
    while begin > start {
        let ch = statement[..begin].chars().next_back()?;
        if ch.is_whitespace() {
            break;
        }
        begin -= ch.len_utf8();
    }
    (begin < cursor).then_some((begin, cursor))
}

fn skip_space(statement: &str, start: usize) -> usize {
    let mut cursor = start;
    while cursor < statement.len() {
        let ch = statement[cursor..].chars().next().unwrap_or_default();
        if !ch.is_whitespace() {
            break;
        }
        cursor += ch.len_utf8();
    }
    cursor
}

fn trim_span(statement: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    let start = skip_space(statement, start);
    let mut end = end;
    while end > start {
        let ch = statement[..end].chars().next_back()?;
        if !ch.is_whitespace() {
            break;
        }
        end -= ch.len_utf8();
    }
    (start < end).then_some((start, end))
}
