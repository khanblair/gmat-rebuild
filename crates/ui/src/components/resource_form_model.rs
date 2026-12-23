//! Model of a resource property page: fields, edits, errors, groups and search.
//!
//! No interface types live here, so these rules can be tested without a window. The caller maps
//! the engine's describe reply and the script's values into [`FieldSpec`] values.

use std::collections::BTreeSet;

use super::{
    resource_form_label::readable_label,
    resource_layout::{SectionSpec, layout_for},
    resource_sections::{Section, plan_sections},
};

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
    /// On and off switch.
    Switch,
    /// One button per allowed value.
    Choice,
    /// Editable text field. Also the fallback for every other kind.
    Text,
}

/// A field with its edit and error state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormField {
    spec: FieldSpec,
    current: String,
    error: Option<String>,
}

impl FormField {
    fn new(spec: FieldSpec) -> Self {
        let current = spec.value.clone();
        Self {
            spec,
            current,
            error: None,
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

    /// Readable label built from the engine name.
    #[must_use]
    pub fn label(&self) -> String {
        readable_label(&self.spec.name)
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
        } else if self.spec.kind == FieldKind::Boolean {
            Control::Switch
        } else if !self.spec.allowed.is_empty() {
            Control::Choice
        } else {
            Control::Text
        }
    }
}

/// A group heading in the field list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldGroup {
    Values,
    Links,
    ReadOnly,
}

impl FieldGroup {
    /// Groups in the order they are listed.
    pub const ALL: [Self; 3] = [Self::Values, Self::Links, Self::ReadOnly];

    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Values => "Values",
            Self::Links => "Links to other resources",
            Self::ReadOnly => "Read only",
        }
    }
}

/// One line of the field list: a group heading, a section heading or a field by index.
/// A section heading carries the section's position in [`ResourceForm::sections`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormRow {
    Group(FieldGroup),
    Section(usize),
    Field(usize),
}

/// Overall state of a property page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormStatus {
    Loading,
    Clean,
    Modified,
    Invalid,
}

impl FormStatus {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Loading => "Loading",
            Self::Clean => "No changes",
            Self::Modified => "Modified",
            Self::Invalid => "Invalid",
        }
    }
}

/// One changed value, as sent to the caller on Apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldChange {
    pub name: String,
    pub value: String,
}

/// A property page for one resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceForm {
    resource: String,
    type_name: String,
    loading: bool,
    fields: Vec<FormField>,
    query: String,
    /// Designed layout for this type, or None for the generic groups.
    layout: Option<&'static [SectionSpec]>,
    /// Positions of the sections the user has collapsed.
    collapsed: BTreeSet<usize>,
}

impl ResourceForm {
    /// A page waiting for the engine's fields.
    #[must_use]
    pub fn loading(resource: impl Into<String>, type_name: impl Into<String>) -> Self {
        Self {
            resource: resource.into(),
            type_name: type_name.into(),
            loading: true,
            fields: Vec::new(),
            query: String::new(),
            layout: None,
            collapsed: BTreeSet::new(),
        }
    }

    /// A page with its fields. A type with a designed layout gets its sections.
    #[must_use]
    pub fn ready(
        resource: impl Into<String>,
        type_name: impl Into<String>,
        specs: Vec<FieldSpec>,
    ) -> Self {
        let type_name = type_name.into();
        Self {
            resource: resource.into(),
            layout: layout_for(&type_name),
            type_name,
            loading: false,
            fields: specs.into_iter().map(FormField::new).collect(),
            query: String::new(),
            collapsed: BTreeSet::new(),
        }
    }

    /// Sections of a designed layout, in order. Empty when the type has no layout.
    #[must_use]
    pub fn sections(&self) -> Vec<Section> {
        self.layout
            .map_or_else(Vec::new, |layout| plan_sections(layout, &self.fields))
    }

    /// Title of a section, or None for a position that is not a section.
    #[must_use]
    pub fn section_title(&self, section: usize) -> Option<String> {
        self.sections().get(section).map(|s| s.title.clone())
    }

    /// Number of fields in a section that carry an engine message. Shown on the heading, so an
    /// error in a collapsed section stays visible.
    #[must_use]
    pub fn section_error_count(&self, section: usize) -> usize {
        self.sections().get(section).map_or(0, |s| {
            s.members
                .iter()
                .filter(|&&index| self.fields[index].error.is_some())
                .count()
        })
    }

    /// True when the section's fields are listed. A search shows matching fields in every
    /// section, so it expands them all.
    #[must_use]
    pub fn section_expanded(&self, section: usize) -> bool {
        !self.query.is_empty() || !self.collapsed.contains(&section)
    }

    /// Collapses an expanded section or expands a collapsed one.
    pub fn toggle_section(&mut self, section: usize) {
        if !self.collapsed.remove(&section) {
            self.collapsed.insert(section);
        }
    }

    #[must_use]
    pub fn resource(&self) -> &str {
        &self.resource
    }

    #[must_use]
    pub fn type_name(&self) -> &str {
        &self.type_name
    }

    #[must_use]
    pub const fn is_loading(&self) -> bool {
        self.loading
    }

    #[must_use]
    pub fn fields(&self) -> &[FormField] {
        &self.fields
    }

    #[must_use]
    pub fn field(&self, index: usize) -> Option<&FormField> {
        self.fields.get(index)
    }

    /// Index of the field with this exact engine name.
    #[must_use]
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.fields.iter().position(|f| f.spec.name == name)
    }

    /// Sets the text of a field. Returns false for an unknown index, a read-only field or an
    /// unchanged value. A changed value drops the field's old error.
    pub fn set_value(&mut self, index: usize, text: &str) -> bool {
        let Some(field) = self.fields.get_mut(index) else {
            return false;
        };
        if field.spec.read_only || field.current == text {
            return false;
        }
        field.current = text.to_owned();
        field.error = None;
        true
    }

    /// Sets the engine message for the field with this exact name. Returns false if no field has it.
    pub fn set_error(&mut self, name: &str, message: Option<String>) -> bool {
        let Some(index) = self.index_of(name) else {
            return false;
        };
        self.fields[index].error = message;
        true
    }

    /// Removes every engine message.
    pub fn clear_errors(&mut self) {
        for field in &mut self.fields {
            field.error = None;
        }
    }

    /// Number of fields with an engine message.
    #[must_use]
    pub fn error_count(&self) -> usize {
        self.fields.iter().filter(|f| f.error.is_some()).count()
    }

    /// Number of fields whose value differs from the script.
    #[must_use]
    pub fn modified_count(&self) -> usize {
        self.fields.iter().filter(|f| f.is_modified()).count()
    }

    /// The changed fields only, in field order.
    #[must_use]
    pub fn changes(&self) -> Vec<FieldChange> {
        self.fields
            .iter()
            .filter(|f| f.is_modified())
            .map(|f| FieldChange {
                name: f.spec.name.clone(),
                value: f.current.clone(),
            })
            .collect()
    }

    /// Restores every value to the script's value.
    pub fn revert(&mut self) {
        for field in &mut self.fields {
            field.current.clone_from(&field.spec.value);
        }
    }

    /// Loading first, then invalid (any engine message), then modified, then clean.
    #[must_use]
    pub fn status(&self) -> FormStatus {
        if self.loading {
            FormStatus::Loading
        } else if self.error_count() > 0 {
            FormStatus::Invalid
        } else if self.modified_count() > 0 {
            FormStatus::Modified
        } else {
            FormStatus::Clean
        }
    }

    /// The current search text.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn set_query(&mut self, query: &str) {
        self.query = query.trim().to_owned();
    }

    /// Group a field is listed under.
    #[must_use]
    pub fn group_of(&self, index: usize) -> Option<FieldGroup> {
        let field = self.fields.get(index)?;
        Some(if field.spec.read_only {
            FieldGroup::ReadOnly
        } else if field.spec.kind.is_link() {
            FieldGroup::Links
        } else {
            FieldGroup::Values
        })
    }

    /// True when the field matches the search: its exact name or its label contains the query,
    /// ignoring case. An empty query matches every field.
    #[must_use]
    pub fn matches(&self, index: usize) -> bool {
        let Some(field) = self.fields.get(index) else {
            return false;
        };
        if self.query.is_empty() {
            return true;
        }
        let query = self.query.to_lowercase();
        field.spec.name.to_lowercase().contains(&query)
            || field.label().to_lowercase().contains(&query)
    }

    /// Rows for the field list: a heading for each non-empty group, then its matching fields.
    /// A type with a designed layout gets a heading for each section with matches instead.
    #[must_use]
    pub fn rows(&self) -> Vec<FormRow> {
        if self.layout.is_some() {
            return self.section_rows();
        }
        let mut rows = Vec::new();
        for group in FieldGroup::ALL {
            let members: Vec<usize> = (0..self.fields.len())
                .filter(|&index| self.group_of(index) == Some(group) && self.matches(index))
                .collect();
            if members.is_empty() {
                continue;
            }
            rows.push(FormRow::Group(group));
            rows.extend(members.into_iter().map(FormRow::Field));
        }
        rows
    }

    /// Rows for a designed layout: a heading for each section with matching fields, then those
    /// fields unless the section is collapsed.
    fn section_rows(&self) -> Vec<FormRow> {
        let mut rows = Vec::new();
        for (section, planned) in self.sections().iter().enumerate() {
            let members: Vec<usize> = planned
                .members
                .iter()
                .copied()
                .filter(|&index| self.matches(index))
                .collect();
            if members.is_empty() {
                continue;
            }
            rows.push(FormRow::Section(section));
            if self.section_expanded(section) {
                rows.extend(members.into_iter().map(FormRow::Field));
            }
        }
        rows
    }
}
