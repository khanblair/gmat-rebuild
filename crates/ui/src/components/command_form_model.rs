//! Model of a GMAT command property page.

use crate::components::resource_form_model::{FieldKind, FieldSpec};

#[cfg(test)]
mod guard_tests;
#[cfg(test)]
mod listed_tests;
mod parser;
mod scan;
#[cfg(test)]
mod spacecraft_tests;

const DESIGNED_COMMANDS: [&str; 34] = [
    "Propagate",
    "Maneuver",
    "BeginFiniteBurn",
    "EndFiniteBurn",
    "Target",
    "Vary",
    "Achieve",
    "Optimize",
    "Minimize",
    "NonlinearConstraint",
    "Report",
    "Toggle",
    "Assignment",
    "If",
    "For",
    "While",
    "Write",
    "BeginFileThrust",
    "EndFileThrust",
    "ClearPlot",
    "MarkPoint",
    "PenUp",
    "PenDown",
    "UpdateDynamicData",
    "CommandEcho",
    "Global",
    "FindEvents",
    "RunSimulator",
    "RunEstimator",
    "RunSmoother",
    "Set",
    "CallGmatFunction",
    "CallMatlabFunction",
    "CallPythonFunction",
];

/// A named value shown by a command panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandField {
    name: String,
    value: String,
}

impl CommandField {
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FieldSpan {
    pub(super) name: String,
    pub(super) start: usize,
    pub(super) end: usize,
}

/// The layout chosen for a command statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandLayout {
    Designed,
    Statement,
}

/// A command statement and the fields the command panel understands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandForm {
    command_type: String,
    original_statement: String,
    statement: String,
    fields: Vec<CommandField>,
    spans: Vec<FieldSpan>,
    layout: CommandLayout,
}

impl CommandForm {
    /// Builds a form from GMAT's command type and its original script statement.
    #[must_use]
    pub fn new(command_type: impl Into<String>, statement: impl Into<String>) -> Self {
        let command_type = command_type.into();
        let statement = statement.into();
        let spans = if is_designed_command(&command_type) {
            parser::parse_fields(&command_type, &statement)
        } else {
            Vec::new()
        };
        let layout = if spans.is_empty() {
            CommandLayout::Statement
        } else {
            CommandLayout::Designed
        };
        let fields = if spans.is_empty() {
            vec![CommandField {
                name: command_type.clone(),
                value: statement.clone(),
            }]
        } else {
            make_fields(&statement, &spans)
        };
        Self {
            command_type,
            original_statement: statement.clone(),
            statement,
            fields,
            spans,
            layout,
        }
    }

    #[must_use]
    pub fn command_type(&self) -> &str {
        &self.command_type
    }

    #[must_use]
    pub fn statement(&self) -> &str {
        &self.statement
    }

    #[must_use]
    pub fn original_statement(&self) -> &str {
        &self.original_statement
    }

    #[must_use]
    pub const fn layout(&self) -> CommandLayout {
        self.layout
    }

    #[must_use]
    pub fn fields(&self) -> &[CommandField] {
        &self.fields
    }

    #[must_use]
    pub fn field(&self, name: &str) -> Option<&CommandField> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// Specs compatible with the resource form and field row components.
    #[must_use]
    pub fn field_specs(&self) -> Vec<FieldSpec> {
        self.fields
            .iter()
            .map(|field| FieldSpec {
                name: field.name.clone(),
                kind: FieldKind::Text,
                value: field.value.clone(),
                allowed: Vec::new(),
                unit: None,
                read_only: false,
                default: None,
            })
            .collect()
    }

    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.statement != self.original_statement
    }

    /// Why `value` cannot be written to the field `name`, or `None` when it is safe. A name that is
    /// not a field of this form means the whole statement.
    #[must_use]
    pub fn field_problem(&self, name: &str, value: &str) -> Option<&'static str> {
        let whole_statement = self.spans.iter().all(|span| span.name != name);
        scan::value_problem(value, whole_statement)
    }

    /// Replaces one understood field and reparses the statement for the next edit. A value that
    /// would change the statement's structure is refused: the statement stays as it was.
    pub fn set_field(&mut self, name: &str, value: &str) -> bool {
        if self.field_problem(name, value).is_some() {
            return false;
        }
        let Some(span) = self.spans.iter().find(|span| span.name == name) else {
            return self.set_statement(name, value);
        };
        if self.statement.get(span.start..span.end) == Some(value) {
            return false;
        }
        self.statement.replace_range(span.start..span.end, value);
        self.refresh();
        true
    }

    /// Replaces the whole statement when a statement-layout form names its command.
    fn set_statement(&mut self, name: &str, value: &str) -> bool {
        if self.layout != CommandLayout::Statement || self.command_type != name {
            return false;
        }
        if self.statement == value {
            return false;
        }
        self.statement = value.to_owned();
        self.fields[0].value = self.statement.clone();
        true
    }

    /// Restores the exact statement that was supplied to [`Self::new`].
    pub fn revert(&mut self) {
        self.statement.clone_from(&self.original_statement);
        self.refresh();
    }

    fn refresh(&mut self) {
        let spans = if is_designed_command(&self.command_type) {
            parser::parse_fields(&self.command_type, &self.statement)
        } else {
            Vec::new()
        };
        self.layout = if spans.is_empty() {
            CommandLayout::Statement
        } else {
            CommandLayout::Designed
        };
        self.fields = if spans.is_empty() {
            vec![CommandField {
                name: self.command_type.clone(),
                value: self.statement.clone(),
            }]
        } else {
            make_fields(&self.statement, &spans)
        };
        self.spans = spans;
    }
}

fn is_designed_command(command_type: &str) -> bool {
    DESIGNED_COMMANDS
        .iter()
        .any(|name| name.eq_ignore_ascii_case(command_type))
}

fn make_fields(statement: &str, spans: &[FieldSpan]) -> Vec<CommandField> {
    spans
        .iter()
        .filter_map(|span| {
            statement
                .get(span.start..span.end)
                .map(|value| CommandField {
                    name: span.name.clone(),
                    value: value.to_owned(),
                })
        })
        .collect()
}
