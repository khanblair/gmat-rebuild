//! Splits a resource's fields into the sections of its layout. No interface types live here.

use super::{
    resource_form_model::FormField,
    resource_layout::{OTHER_TITLE, SectionSpec},
};

/// One section of a page: its title and the indices of its fields, in layout order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub members: Vec<usize>,
}

/// Places each field in the first section that names it. A layout name the caller does not
/// give is skipped, and a section with no fields is left out. Fields that no section names go
/// into a last section titled "Other", so no field is lost.
#[must_use]
pub fn plan_sections(layout: &[SectionSpec], fields: &[FormField]) -> Vec<Section> {
    let mut placed = vec![false; fields.len()];
    let mut sections = Vec::new();
    for spec in layout {
        let mut members = Vec::new();
        for name in spec.fields {
            let found = fields.iter().position(|field| field.name() == *name);
            if let Some(index) = found.filter(|&index| !placed[index]) {
                placed[index] = true;
                members.push(index);
            }
        }
        if !members.is_empty() {
            sections.push(Section {
                title: spec.title.to_owned(),
                members,
            });
        }
    }
    let rest: Vec<usize> = (0..fields.len()).filter(|&index| !placed[index]).collect();
    if !rest.is_empty() {
        sections.push(Section {
            title: OTHER_TITLE.to_owned(),
            members: rest,
        });
    }
    sections
}
