//! One field of a resource page: what the caller gives, and the user's edit and error state.

use super::resource_form_label::readable_label;

/// How the engine says a field's value is shaped. A name not listed here becomes
/// [`FieldKind::Unknown`] and gets a text field, so no field is unreachable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKind {
    Real,
    Integer,
    Boolean,
    Text,
    Reference,
    List,
    Array,
    Unknown(String),
}

impl FieldKind {
    /// Maps the engine's type name, for example `Real`, `String` or `Enumeration`.
    #[must_use]
    pub fn from_engine_type(type_name: &str) -> Self {
        match type_name {
            "Real" => Self::Real,
            "Integer" => Self::Integer,
            "Boolean" => Self::Boolean,
            "String" | "Enumeration" => Self::Text,
            "Reference" | "Object" => Self::Reference,
            "List" | "StringList" | "ObjectList" => Self::List,
            "Array" | "RealArray" | "ObjectArray" => Self::Array,
            other => Self::Unknown(other.to_owned()),
        }
    }

    /// True for fields that point at other resources or hold lists of them.
    #[must_use]
    pub const fn is_link(&self) -> bool {
        matches!(self, Self::Reference | Self::List | Self::Array)
    }
}

/// One field as the caller gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSpec {
    pub name: String,
    pub kind: FieldKind,
    /// Current value text, as the script holds it.
    pub value: String,
    /// Allowed values, when the engine gives them. Empty means free text.
    pub allowed: Vec<String>,
    /// Unit shown beside the value, when the engine gives one.
    pub unit: Option<String>,
    /// True when the engine does not let the user change the field.
    pub read_only: bool,
    /// The engine's default, shown as a placeholder while the script leaves the field unset.
    /// It is never written to the script.
    pub default: Option<String>,
}

/// The control a field is drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    /// Read-only value shown as text.
    ReadOnly,
    /// One button that opens the list of allowed values.
    Choice,
    /// Editable text field. Also the fallback for every other kind.
    Text,
}

/// A field with its edit and error state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormField {
    pub(super) spec: FieldSpec,
    pub(super) current: String,
    pub(super) error: Option<String>,
    /// The words on the row. A designed page names them; other fields are read from the name.
    pub(super) label: String,
}

impl FormField {
    pub(super) fn new(mut spec: FieldSpec) -> Self {
        // A Boolean is picked from its two words, so it is never typed.
        if spec.kind == FieldKind::Boolean && spec.allowed.is_empty() {
            spec.allowed = vec!["true".to_owned(), "false".to_owned()];
        }
        let current = spec.value.clone();
        let label = readable_label(&spec.name);
        Self {
            spec,
            current,
            error: None,
            label,
        }
    }

    #[must_use]
    pub const fn spec(&self) -> &FieldSpec {
        &self.spec
    }

    /// The exact engine name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.spec.name
    }

    /// The label of the row: the designed page's words, or words built from the engine name.
    #[must_use]
    pub fn label(&self) -> String {
        self.label.clone()
    }

    /// The value the user sees now.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.current
    }

    /// The engine's default for this field. The input shows it only while the field is empty.
    #[must_use]
    pub fn default_text(&self) -> Option<&str> {
        self.spec.default.as_deref()
    }

    /// The engine's message for this field, if any.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// True when the current value differs from the script's value.
    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.current != self.spec.value
    }

    /// The control this field is drawn with.
    #[must_use]
    pub fn control(&self) -> Control {
        if self.spec.read_only {
            Control::ReadOnly
        } else if !self.spec.allowed.is_empty() {
            Control::Choice
        } else {
            Control::Text
        }
    }
}
