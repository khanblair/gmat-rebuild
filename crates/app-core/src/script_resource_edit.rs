//! Text edits for the resource actions. Each function takes the current text
//! and its model and returns the whole new text. Only the bytes the edit names
//! change; comments, spacing and line endings elsewhere stay as they were.

use crate::script_lex::{Script, TokenKind};
use crate::script_resources::{
    Model, Origin, Refusal, assignment, check_name, check_path, check_value, is_bare_assignment,
    is_identifier, is_value_resource, refuse,
};

/// Refuses a new line that does not lex back to exactly one header statement.
/// The lexer is the same one that reads the file, so a line that passes here
/// cannot split into two statements or leave a branch open when it is written.
fn check_one_statement(line: &str) -> Result<(), Refusal> {
    let script = match Script::parse(line) {
        Ok(script) => script,
        Err(err) => {
            return refuse(format!("the new line cannot be read: {}", err.reason));
        }
    };
    if script.statements.len() != 1 || script.begin.is_some() || !script.includes.is_empty() {
        return refuse("the new line would not hold exactly one statement");
    }
    Ok(())
}

/// One replacement of the bytes `start..end` with `text`. An insert has `start == end`.
struct Splice {
    start: usize,
    end: usize,
    text: String,
}

/// Applies splices that do not overlap, in any order.
fn apply(text: &str, mut splices: Vec<Splice>) -> String {
    splices.sort_by_key(|splice| splice.start);
    let mut out = String::with_capacity(text.len() + 64);
    let mut last = 0;
    for splice in &splices {
        out.push_str(&text[last..splice.start]);
        out.push_str(&splice.text);
        last = splice.end;
    }
    out.push_str(&text[last..]);
    out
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

/// Inserts whole lines at `at`, which must be the start of a line (or the end of the text).
fn insert_lines(text: &str, at: usize, lines: &[String]) -> String {
    let eol = eol_of(text);
    let mut block = String::new();
    if at == text.len() && !text.is_empty() && !text.ends_with('\n') {
        block.push_str(eol);
    }
    for line in lines {
        block.push_str(line);
        block.push_str(eol);
    }
    let splice = Splice {
        start: at,
        end: at,
        text: block,
    };
    apply(text, vec![splice])
}

/// The leading spaces and tabs of the line that starts at `line_start`.
fn indent_at(text: &str, line_start: usize) -> String {
    text[line_start..]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect()
}

/// Refuses an insert into the header when a body statement starts on the same line.
fn check_header_insert(model: &Model, at: usize) -> Result<(), Refusal> {
    if let Some(begin) = model.script.begin
        && model.script.statements[begin].start < at
    {
        return refuse(
            "BeginMissionSequence shares a line with a statement, so there is no free header line; put it on its own line",
        );
    }
    Ok(())
}

/// The byte offset of the line after the last header statement or `#Include`.
/// With no header item the offset is 0.
fn header_insert_point(text: &str, model: &Model) -> Result<usize, Refusal> {
    let script = &model.script;
    let mut last: Option<usize> = None;
    for stmt in &script.statements[..script.header_len()] {
        last = Some(last.map_or(stmt.semi, |seen| seen.max(stmt.semi)));
    }
    for inc in script.includes.iter().filter(|inc| inc.before_begin) {
        last = Some(last.map_or(inc.end, |seen| seen.max(inc.end)));
    }
    let at = last.map_or(0, |offset| line_after(text, offset));
    check_header_insert(model, at)?;
    Ok(at)
}

/// The last dotted `Value` write to a resource in the header.
fn last_dotted_value(model: &Model, name: &str) -> Option<usize> {
    model.script.statements[..model.script.header_len()]
        .iter()
        .enumerate()
        .filter_map(|(index, stmt)| {
            let (resource, path, _) = assignment(stmt)?;
            (resource == name && path == "Value" && !is_bare_assignment(stmt)).then_some(index)
        })
        .next_back()
}

/// Sets `name.path` to `value`. The last header line that assigns the field
/// gets the new value. With no such line, a new line goes after the last header
/// line of the resource.
pub(crate) fn set_field(
    text: &str,
    model: &Model,
    name: &str,
    path: &str,
    value: &str,
) -> Result<String, Refusal> {
    model.check_for_edit()?;
    let value = value.trim();
    check_path(path)?;
    check_value(value)?;
    let resource = model.script_resource(name)?;
    let bare_value = path == "Value" && is_value_resource(resource);
    let dotted_value = bare_value.then(|| last_dotted_value(model, name)).flatten();
    let new_line = if bare_value {
        format!("{name} = {value};")
    } else {
        format!("{name}.{path} = {value};")
    };
    check_one_statement(&new_line)?;
    if let Some(field) = model.fields_of(name).into_iter().rfind(|f| f.path == path) {
        if dotted_value.is_some_and(|index| index > field.stmt) {
            return refuse(format!(
                "a later {name}.Value assignment would override this value"
            ));
        }
        let stmt = &model.script.statements[field.stmt];
        if stmt
            .comments
            .iter()
            .any(|&(start, _)| start > field.eq && start < field.semi)
        {
            return refuse(format!(
                "line {}: a comment sits inside the value of {name}.{path}, so the value cannot be replaced",
                field.line
            ));
        }
        let splice = Splice {
            start: field.eq + 1,
            end: field.semi,
            text: format!(" {value}"),
        };
        return Ok(apply(text, vec![splice]));
    }
    insert_field(text, model, name, &new_line, dotted_value)
}

/// Adds a field after the last header statement that writes this resource.
fn insert_field(
    text: &str,
    model: &Model,
    name: &str,
    new_line: &str,
    dotted_value: Option<usize>,
) -> Result<String, Refusal> {
    let last_stmt = model
        .resources
        .iter()
        .filter(|res| res.name == name && res.origin == Origin::Script)
        .map(|res| res.stmt)
        .chain(model.fields_of(name).into_iter().map(|field| field.stmt))
        .chain(dotted_value)
        .max();
    let Some(last_stmt) = last_stmt else {
        return refuse(format!("there is no header line for {name}"));
    };
    let stmt = &model.script.statements[last_stmt];
    let at = line_after(text, stmt.semi);
    check_header_insert(model, at)?;
    let indent = indent_at(text, model.script.line_start_of(stmt.start));
    let line = format!("{indent}{new_line}");
    Ok(insert_lines(text, at, &[line]))
}

/// Adds `Create type_name name;` in the header. With `clone_from`, the new
/// resource also gets a copy of each header field of that resource.
pub(crate) fn add_resource(
    text: &str,
    model: &Model,
    type_name: &str,
    name: &str,
    clone_from: Option<&str>,
) -> Result<String, Refusal> {
    model.check_for_edit()?;
    check_name(name)?;
    if !is_identifier(type_name) {
        return refuse(format!("{type_name} is not a valid resource type"));
    }
    if model.resource(name).is_some() {
        return refuse(format!("there is already a resource named {name}"));
    }
    let mut lines = vec![format!("Create {type_name} {name};")];
    if let Some(source) = clone_from {
        let source_res = model.script_resource(source)?;
        if source_res.type_name != type_name {
            return refuse(format!(
                "{source} is a {}, not a {type_name}, so it cannot be copied",
                source_res.type_name
            ));
        }
        for field in model.fields_of(source) {
            let value = text[field.eq + 1..field.semi].trim();
            check_value(value)?;
            if field.path == "Value" && is_value_resource(source_res) {
                lines.push(format!("{name} = {value};"));
            } else {
                lines.push(format!("{name}.{} = {value};", field.path));
            }
        }
    }
    for line in &lines {
        check_one_statement(line)?;
    }
    let at = header_insert_point(text, model)?;
    Ok(insert_lines(text, at, &lines))
}

/// Renames a script resource and every token that refers to it. A token after
/// `.` is a field name and stays. Strings and comments are not tokens, so they stay.
pub(crate) fn rename_resource(
    text: &str,
    model: &Model,
    name: &str,
    new_name: &str,
) -> Result<String, Refusal> {
    model.check_for_edit()?;
    check_name(new_name)?;
    model.script_resource(name)?;
    if name == new_name {
        return refuse("the new name is the same as the old name");
    }
    if model.resource(new_name).is_some() {
        return refuse(format!("there is already a resource named {new_name}"));
    }
    if let Some(inc) = model.includes.first() {
        return refuse(format!(
            "the mission includes {}, and references in included files cannot be checked, so rename is refused",
            inc.name
        ));
    }
    let mut splices = Vec::new();
    for stmt in &model.script.statements {
        let tokens = &stmt.tokens;
        let is_create = tokens[0].is_word("Create");
        for (index, token) in tokens.iter().enumerate() {
            if token.kind != TokenKind::Word || (index > 0 && tokens[index - 1].is_sym('.')) {
                continue;
            }
            let line = model.script.line_of(token.start);
            if token.text == new_name {
                return refuse(format!(
                    "line {line}: {new_name} is already used in the script"
                ));
            }
            if token.text != name {
                continue;
            }
            if is_create && index == 1 {
                return refuse(format!(
                    "line {line}: {name} is also the type name of a Create statement, so the references cannot be told apart"
                ));
            }
            let is_assignment = assignment(stmt).is_some();
            if !is_create && index == 0 && !is_assignment {
                return refuse(format!(
                    "line {line}: {name} is also used as a command word, so the references cannot be told apart"
                ));
            }
            splices.push(Splice {
                start: token.start,
                end: token.end,
                text: new_name.to_string(),
            });
        }
    }
    Ok(apply(text, splices))
}

/// Removes a script resource: its `Create` line and its header assignments.
/// Refused while another statement refers to it, or when its lines hold other statements.
pub(crate) fn remove_resource(text: &str, model: &Model, name: &str) -> Result<String, Refusal> {
    model.check_for_edit()?;
    let resource = model.script_resource(name)?;
    if let Some(inc) = model.includes.first() {
        return refuse(format!(
            "the mission includes {}, and references in included files cannot be checked, so remove is refused",
            inc.name
        ));
    }
    if resource.names_in_stmt > 1 {
        return refuse(format!(
            "line {}: {name} shares a Create statement with other resources; remove those first",
            resource.line
        ));
    }
    let mut own: Vec<usize> = vec![resource.stmt];
    own.extend(model.fields_of(name).iter().map(|field| field.stmt));
    own.sort_unstable();
    own.dedup();
    let refs = references_outside(model, name, &own);
    if !refs.is_empty() {
        let shown: Vec<String> = refs.iter().take(5).map(usize::to_string).collect();
        let more = if refs.len() > 5 { " and more" } else { "" };
        return refuse(format!(
            "{name} is still used at line {}{more}; remove those references first",
            shown.join(", ")
        ));
    }
    let ranges = whole_line_ranges(text, model, &own)?;
    let splices = ranges
        .into_iter()
        .map(|(start, end)| Splice {
            start,
            end,
            text: String::new(),
        })
        .collect();
    Ok(apply(text, splices))
}

/// The lines (1-based) of tokens that name `name` outside the statements in `own`.
fn references_outside(model: &Model, name: &str, own: &[usize]) -> Vec<usize> {
    let mut lines = Vec::new();
    for (index, stmt) in model.script.statements.iter().enumerate() {
        if own.contains(&index) {
            continue;
        }
        for (at, token) in stmt.tokens.iter().enumerate() {
            let after_dot = at > 0 && stmt.tokens[at - 1].is_sym('.');
            if token.is_word(name) && !after_dot {
                lines.push(model.script.line_of(token.start));
            }
        }
    }
    lines
}

/// The merged byte ranges of the whole lines that hold the statements in `own`.
/// Refuses when another statement or an include line shares one of those lines.
fn whole_line_ranges(
    text: &str,
    model: &Model,
    own: &[usize],
) -> Result<Vec<(usize, usize)>, Refusal> {
    let script = &model.script;
    let mut ranges: Vec<(usize, usize)> = own
        .iter()
        .map(|&index| {
            let stmt = &script.statements[index];
            (
                script.line_start_of(stmt.start),
                line_after(text, stmt.semi),
            )
        })
        .collect();
    ranges.sort_unstable();
    let shares = |start: usize, end: usize| ranges.iter().any(|&(s, e)| start < e && end > s);
    for (index, stmt) in script.statements.iter().enumerate() {
        if !own.contains(&index) && shares(stmt.start, stmt.end) {
            return refuse(format!(
                "line {}: a statement on the same line is not part of the resource, so its lines cannot be removed",
                script.line_of(stmt.start)
            ));
        }
    }
    for inc in &script.includes {
        if shares(inc.start, inc.end) {
            return refuse(format!(
                "line {}: a #Include shares a line with the resource, so its lines cannot be removed",
                script.line_of(inc.start)
            ));
        }
    }
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (start, end) in ranges {
        let extends = merged.last().is_some_and(|last| start <= last.1);
        if extends {
            if let Some(last) = merged.last_mut() {
                last.1 = last.1.max(end);
            }
        } else {
            merged.push((start, end));
        }
    }
    Ok(merged)
}

#[cfg(test)]
#[path = "script_resource_tests.rs"]
mod tests;
