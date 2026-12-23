//! The resources a mission declares and the fields it sets on them, read from
//! the parsed mission script and from its `#Include` files.
//!
//! Only the header (the statements before `BeginMissionSequence`) declares
//! resources and sets fields. Anything this reader does not recognise is
//! left alone here; the edit code refuses when it cannot prove a change is safe.

use std::collections::HashSet;

use crate::script_lex::{Script, Statement, TokenKind};

/// Most resources one mission may declare. Edits to a larger mission are refused.
pub(crate) const MAX_RESOURCES: usize = 512;
/// Longest value accepted for a field, in characters.
pub(crate) const MAX_VALUE_CHARS: usize = 4096;
/// Most bytes one load reads: the mission and every include it reads.
pub(crate) const MAX_LOAD_BYTES: u64 = 8 * 1024 * 1024;
/// Most tokens one load holds: the mission and every include it reads.
pub(crate) const MAX_LOAD_TOKENS: usize = 400_000;

/// Words that cannot be resource names, compared without regard to case.
/// These are the GMAT command and keyword words from the engine's command sources.
const RESERVED_NAMES: &[&str] = &[
    "GMAT",
    "Create",
    "BeginMissionSequence",
    "Achieve",
    "Assignment",
    "BeginFiniteBurn",
    "BeginFunction",
    "BeginScript",
    "ClearPlot",
    "Else",
    "ElseIf",
    "EndFiniteBurn",
    "EndFor",
    "EndFunction",
    "EndIf",
    "EndOptimize",
    "EndScript",
    "EndTarget",
    "EndWhile",
    "FindEvents",
    "For",
    "Global",
    "If",
    "Include",
    "ManageObject",
    "MarkPoint",
    "Maneuver",
    "Minimize",
    "NoOp",
    "NonlinearConstraint",
    "Optimize",
    "PenDown",
    "PenUp",
    "Propagate",
    "Report",
    "ReportFile",
    "Stop",
    "Target",
    "Toggle",
    "Vary",
    "While",
];

/// Running totals for one load of a mission and the includes it reads.
#[derive(Debug, Default)]
pub(crate) struct LoadBudget {
    bytes: u64,
    tokens: usize,
}

impl LoadBudget {
    /// Adds one file's bytes and tokens. Refuses once either total passes its cap.
    pub(crate) fn add(&mut self, bytes: usize, tokens: usize) -> Result<(), Refusal> {
        self.bytes = self.bytes.saturating_add(bytes as u64);
        self.tokens = self.tokens.saturating_add(tokens);
        if self.bytes > MAX_LOAD_BYTES {
            return refuse(format!(
                "the mission and its includes are more than {} MiB in total",
                MAX_LOAD_BYTES / (1024 * 1024)
            ));
        }
        if self.tokens > MAX_LOAD_TOKENS {
            return refuse(format!(
                "the mission and its includes hold more than {MAX_LOAD_TOKENS} tokens"
            ));
        }
        Ok(())
    }
}

/// A change that cannot be made safely. The text says why, for the caller to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refusal(pub(crate) String);

/// Returns a refusal with the given reason.
pub(crate) fn refuse<T>(message: impl Into<String>) -> Result<T, Refusal> {
    Err(Refusal(message.into()))
}

/// Which file declares a resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Origin {
    Script,
    /// The name of the `#Include` file that declares it.
    Include(String),
}

/// One resource declared by a `Create` statement in the header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Resource {
    pub(crate) name: String,
    pub(crate) type_name: String,
    pub(crate) origin: Origin,
    /// Index of the `Create` statement in its own file. Meaningful for script resources only.
    pub(crate) stmt: usize,
    /// 1-based line of the `Create` statement in its own file.
    pub(crate) line: usize,
    /// How many names the same `Create` statement declares.
    pub(crate) names_in_stmt: usize,
}

/// Whether a resource stores its value in a bare assignment.
pub(crate) fn is_value_resource(resource: &Resource) -> bool {
    matches!(resource.type_name.as_str(), "Variable" | "String")
}

/// One header assignment `Name[.Path] = value;` to a resource. Bare assignments
/// use the synthetic `Value` path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) resource: String,
    /// The field path below the resource, dots kept, for example `Orbit.SMA`.
    pub(crate) path: String,
    /// Index of the statement in the mission script.
    pub(crate) stmt: usize,
    /// Byte offset of the `=`.
    pub(crate) eq: usize,
    /// Byte offset of the closing `;`.
    pub(crate) semi: usize,
    /// 1-based line of the statement's first token.
    pub(crate) line: usize,
}

/// One `#Include` of the mission and whether its file could be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IncludeInfo {
    pub(crate) name: String,
    pub(crate) readable: bool,
}

/// The resources and fields of one mission, and its includes.
#[derive(Debug)]
pub(crate) struct Model {
    pub(crate) script: Script,
    pub(crate) resources: Vec<Resource>,
    pub(crate) fields: Vec<Field>,
    pub(crate) includes: Vec<IncludeInfo>,
}

impl Model {
    /// Builds the model. `included` holds each include's name with its parsed
    /// script, or `None` when the file could not be read or parsed.
    pub(crate) fn build(
        script: Script,
        included: Vec<(String, Option<Script>)>,
    ) -> Result<Self, Refusal> {
        let mut resources = declarations(&script, &Origin::Script)?;
        let mut includes = Vec::new();
        for (name, parsed) in included {
            let origin = Origin::Include(name.clone());
            let found = parsed.and_then(|inc| declarations(&inc, &origin).ok());
            let readable = found.is_some();
            resources.extend(found.unwrap_or_default());
            includes.push(IncludeInfo { name, readable });
        }
        if resources.len() > MAX_RESOURCES {
            return refuse(format!(
                "the mission declares more than {MAX_RESOURCES} resources"
            ));
        }
        let fields = fields_of(&script, &resources);
        Ok(Self {
            script,
            resources,
            fields,
            includes,
        })
    }

    /// The first resource with this name, from the mission or an include.
    pub(crate) fn resource(&self, name: &str) -> Option<&Resource> {
        self.resources.iter().find(|resource| resource.name == name)
    }

    /// The resource with this name, if the mission itself declares it.
    /// An included resource is refused, because it is not changed here.
    pub(crate) fn script_resource(&self, name: &str) -> Result<&Resource, Refusal> {
        let Some(resource) = self.resource(name) else {
            return refuse(format!("there is no resource named {name}"));
        };
        if let Origin::Include(file) = &resource.origin {
            return refuse(format!(
                "{name} is declared in the included file {file} and is not changed here"
            ));
        }
        Ok(resource)
    }

    /// The header fields that set `name`, in script order.
    pub(crate) fn fields_of(&self, name: &str) -> Vec<&Field> {
        self.fields
            .iter()
            .filter(|field| field.resource == name)
            .collect()
    }

    /// Refuses a mission too large to edit, or one that declares a name twice.
    pub(crate) fn check_for_edit(&self) -> Result<(), Refusal> {
        if self.resources.len() > MAX_RESOURCES {
            return refuse(format!(
                "the mission declares more than {MAX_RESOURCES} resources"
            ));
        }
        for (index, resource) in self.resources.iter().enumerate() {
            if self.resources[..index]
                .iter()
                .any(|earlier| earlier.name == resource.name)
            {
                return refuse(format!("the resource {} is declared twice", resource.name));
            }
        }
        Ok(())
    }
}

/// The resources a file declares in its header.
fn declarations(script: &Script, origin: &Origin) -> Result<Vec<Resource>, Refusal> {
    let mut found = Vec::new();
    for index in 0..script.header_len() {
        let stmt = &script.statements[index];
        let Some((type_name, names)) = create_names(script, stmt)? else {
            continue;
        };
        for name in &names {
            found.push(Resource {
                name: name.clone(),
                type_name: type_name.clone(),
                origin: origin.clone(),
                stmt: index,
                line: script.line_of(stmt.start),
                names_in_stmt: names.len(),
            });
        }
    }
    Ok(found)
}

/// Reads `Create Type Name1 Name2;`. Returns `None` for any other statement.
fn create_names(
    script: &Script,
    stmt: &Statement,
) -> Result<Option<(String, Vec<String>)>, Refusal> {
    let tokens = &stmt.tokens;
    if !tokens[0].is_word("Create") {
        return Ok(None);
    }
    let line = script.line_of(stmt.start);
    let type_name = match tokens.get(1) {
        Some(token) if token.kind == TokenKind::Word && is_identifier(&token.text) => {
            token.text.clone()
        }
        _ => {
            return refuse(format!(
                "line {line}: the Create statement has no valid type"
            ));
        }
    };
    let mut names = Vec::new();
    for token in &tokens[2..] {
        if token.is_sym(',') {
            continue;
        }
        if token.kind != TokenKind::Word || !is_identifier(&token.text) {
            return refuse(format!(
                "line {line}: a name in the Create statement cannot be read"
            ));
        }
        names.push(token.text.clone());
    }
    if names.is_empty() {
        return refuse(format!("line {line}: the Create statement names nothing"));
    }
    Ok(Some((type_name, names)))
}

/// Reads `[GMAT] Name[.Path] = ...;`. Bare assignments use the `Value` path.
/// Returns the name, path and byte offset of the `=`.
pub(crate) fn assignment(stmt: &Statement) -> Option<(String, String, usize)> {
    let tokens = &stmt.tokens;
    let mut at = 0;
    if tokens.len() > 2 && tokens[0].is_word("GMAT") && tokens[1].kind == TokenKind::Word {
        at = 1;
    }
    let name = tokens
        .get(at)
        .filter(|token| token.kind == TokenKind::Word)?;
    let mut next = at + 1;
    let mut parts = Vec::new();
    while tokens.get(next).is_some_and(|token| token.is_sym('.')) {
        let part = tokens
            .get(next + 1)
            .filter(|token| token.kind == TokenKind::Word)?;
        parts.push(part.text.clone());
        next += 2;
    }
    let bare = parts.is_empty() && tokens.get(next).is_some_and(|token| token.is_sym('='));
    if parts.is_empty() && !bare {
        return None;
    }
    let eq = tokens.get(next).filter(|token| token.is_sym('='))?;
    let path = if bare {
        "Value".to_string()
    } else {
        parts.join(".")
    };
    Some((name.text.clone(), path, eq.start))
}

/// Whether an assignment has no dotted field path.
pub(crate) fn is_bare_assignment(stmt: &Statement) -> bool {
    let tokens = &stmt.tokens;
    let mut at = 0;
    if tokens.len() > 2 && tokens[0].is_word("GMAT") && tokens[1].kind == TokenKind::Word {
        at = 1;
    }
    tokens.get(at + 1).is_some_and(|token| token.is_sym('='))
}

/// The header assignments whose name is a declared resource.
fn fields_of(script: &Script, resources: &[Resource]) -> Vec<Field> {
    let known: HashSet<&str> = resources.iter().map(|res| res.name.as_str()).collect();
    let mut found = Vec::new();
    for index in 0..script.header_len() {
        let stmt = &script.statements[index];
        let Some((resource, path, eq)) = assignment(stmt) else {
            continue;
        };
        let bare = is_bare_assignment(stmt);
        if !known.contains(resource.as_str()) {
            continue;
        }
        let value_resource = resources
            .iter()
            .any(|candidate| candidate.name == resource && is_value_resource(candidate));
        if (bare && !value_resource) || (!bare && path == "Value" && value_resource) {
            continue;
        }
        found.push(Field {
            resource,
            path,
            stmt: index,
            eq,
            semi: stmt.semi,
            line: script.line_of(stmt.start),
        });
    }
    found
}

/// True for a GMAT identifier: a letter or `_`, then letters, digits or `_`.
pub(crate) fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Refuses a name that GMAT cannot use for a resource.
pub(crate) fn check_name(name: &str) -> Result<(), Refusal> {
    if !is_identifier(name) {
        return refuse(format!("{name} is not a valid GMAT name"));
    }
    if RESERVED_NAMES
        .iter()
        .any(|reserved| reserved.eq_ignore_ascii_case(name))
    {
        return refuse(format!("{name} is a reserved word"));
    }
    Ok(())
}

/// Refuses a field path that is not dotted identifiers.
pub(crate) fn check_path(path: &str) -> Result<(), Refusal> {
    if path.split('.').all(is_identifier) {
        Ok(())
    } else {
        refuse(format!("{path} is not a valid field name"))
    }
}

/// Refuses an empty value or one longer than `MAX_VALUE_CHARS` characters.
fn check_length(value: &str) -> Result<(), Refusal> {
    if value.is_empty() {
        return refuse("the value is empty");
    }
    if value.chars().count() > MAX_VALUE_CHARS {
        return refuse(format!(
            "the value is longer than {MAX_VALUE_CHARS} characters"
        ));
    }
    Ok(())
}

/// Refuses a value that could hold more than one statement, or that cannot be
/// read safely. A value is one line, has no `;` outside `[ ]`, no `"` (GMAT only
/// quotes with `'`), no `%`, `#`, `=` or `...` outside quotes, and has balanced
/// quotes and brackets.
pub(crate) fn check_value(value: &str) -> Result<(), Refusal> {
    check_length(value)?;
    let chars: Vec<char> = value.chars().collect();
    let mut quote: Option<char> = None;
    let mut brackets: Vec<char> = Vec::new();
    for (index, &c) in chars.iter().enumerate() {
        if c == '\r' || c == '\n' {
            return refuse("the value must be on one line");
        }
        if c.is_control() && c != '\t' {
            return refuse("the value has a control character");
        }
        if c == '"' {
            return refuse("the value must not contain '\"'; GMAT strings use single quotes");
        }
        if let Some(open) = quote {
            if c == open {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' => quote = Some(c),
            '(' | '[' | '{' => brackets.push(c),
            ')' | ']' | '}' => {
                let expected = match c {
                    ')' => '(',
                    ']' => '[',
                    _ => '{',
                };
                if brackets.pop() != Some(expected) {
                    return refuse("the value has unbalanced brackets");
                }
            }
            // ';' separates matrix rows only directly inside `[ ]` (`[1 0; 0 1]`).
            ';' if brackets.last() == Some(&'[') => {}
            ';' => {
                return refuse("the value must not contain ';' outside quotes and [ ] rows");
            }
            '%' | '#' => {
                return refuse(format!("the value must not contain '{c}' outside quotes"));
            }
            '=' => return refuse("the value must not contain '=' outside quotes"),
            '.' if chars.get(index + 1) == Some(&'.') => {
                return refuse("the value must not contain '...'");
            }
            _ => {}
        }
    }
    if quote.is_some() {
        return refuse("the value has an unclosed quote");
    }
    if !brackets.is_empty() {
        return refuse("the value has unbalanced brackets");
    }
    Ok(())
}
