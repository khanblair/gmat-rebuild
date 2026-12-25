//! Model of a resource property page: fields, edits, errors, groups and search.
//!
//! No interface types live here, so these rules can be tested without a window. The caller maps
//! the engine's describe reply and the script's values into [`FieldSpec`] values.

use std::collections::BTreeSet;

use super::{
    resource_labels::designed_label,
    resource_layout::{SectionSpec, layout_for},
    resource_sections::{Section, plan_sections, starts_closed},
};

pub use super::resource_form_field::{Control, FieldKind, FieldSpec, FormField};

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
    /// Titles of the sections the user has opened or closed against their start state. Titles,
    /// not positions: the sections of a page can change with the values.
    toggled: BTreeSet<String>,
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
            toggled: BTreeSet::new(),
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
        let mut form = Self {
            resource: resource.into(),
            layout: layout_for(&type_name),
            type_name,
            loading: false,
            fields: specs.into_iter().map(FormField::new).collect(),
            query: String::new(),
            toggled: BTreeSet::new(),
        };
        form.relabel();
        form
    }

    /// Gives each field the designed page's label. Some labels follow another field's value,
    /// such as a burn's element names and its axes, so this runs again after each change.
    fn relabel(&mut self) {
        let axes = self.index_of("Axes").map(|index| {
            let field = &self.fields[index];
            match field.value() {
                "" => field.default_text().unwrap_or_default(),
                value => value,
            }
            .to_owned()
        });
        for field in &mut self.fields {
            if let Some(label) = designed_label(&self.type_name, field.name(), axes.as_deref()) {
                field.label = label.to_owned();
            }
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
        !self.query.is_empty()
            || self
                .section_title(section)
                .is_none_or(|title| starts_closed(&title) == self.toggled.contains(&title))
    }

    /// Collapses an expanded section or expands a collapsed one.
    pub fn toggle_section(&mut self, section: usize) {
        let Some(title) = self.section_title(section) else {
            return;
        };
        if !self.toggled.remove(&title) {
            self.toggled.insert(title);
        }
    }

    /// Makes the field with this name visible: opens its section, and drops a search that
    /// hides it.
    pub fn reveal(&mut self, name: &str) {
        let Some(index) = self.index_of(name) else {
            return;
        };
        if !self.matches(index) {
            self.query.clear();
        }
        let holder = self
            .sections()
            .iter()
            .position(|section| section.members.contains(&index));
        if let Some(section) = holder.filter(|&section| !self.section_expanded(section)) {
            self.toggle_section(section);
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
        self.fields.iter().position(|f| f.name() == name)
    }

    /// Sets the text of a field. Returns false for an unknown index, a read-only field or an
    /// unchanged value. A changed value drops the field's old error.
    pub fn set_value(&mut self, index: usize, text: &str) -> bool {
        let Some(field) = self.fields.get_mut(index) else {
            return false;
        };
        if field.spec().read_only || field.current == text {
            return false;
        }
        field.current = text.to_owned();
        field.error = None;
        self.relabel();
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
                name: f.name().to_owned(),
                value: f.current.clone(),
            })
            .collect()
    }

    /// Restores every value to the script's value. A message about a typed value goes with it.
    pub fn revert(&mut self) {
        for field in &mut self.fields {
            if field.is_modified() {
                field.error = None;
            }
            field.current.clone_from(&field.spec.value);
        }
        self.relabel();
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
        Some(if field.spec().read_only {
            FieldGroup::ReadOnly
        } else if field.spec().kind.is_link() {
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
        field.name().to_lowercase().contains(&query)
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
            // A section that starts closed still lists what the user changed or must fix.
            let expanded = self.section_expanded(section);
            let kept = |index: &usize| {
                let field = &self.fields[*index];
                expanded
                    || (starts_closed(&planned.title)
                        && (field.is_modified() || field.error().is_some()))
            };
            rows.extend(members.into_iter().filter(kept).map(FormRow::Field));
        }
        rows
    }
}
