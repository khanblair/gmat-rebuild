//! Splits a resource's fields into the sections of its layout. No interface types live here.

use super::{
    resource_elements::{ELEMENTS_MARK, current_elements, is_element},
    resource_form_model::FormField,
    resource_layout::{OTHER_ELEMENTS_TITLE, OTHER_TITLE, SectionSpec},
};

/// One section of a page: its title and the indices of its fields, in layout order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub members: Vec<usize>,
}

/// True when a section with this title is closed until the user opens it.
#[must_use]
pub fn starts_closed(title: &str) -> bool {
    title == OTHER_ELEMENTS_TITLE
}

/// Places each field in the first section that names it. A layout name the caller does not
/// give is skipped, and a section with no fields is left out. A spacecraft's element fields
/// follow its state type: the others go into "Other element sets", unless the script sets
/// them. Fields that no section names go into a last section titled "Other", so no field is
/// lost.
#[must_use]
pub fn plan_sections(layout: &[SectionSpec], fields: &[FormField]) -> Vec<Section> {
    let mut placed = vec![false; fields.len()];
    let mut sections = Vec::new();
    let mut has_elements = false;
    for spec in layout {
        let mut members = Vec::new();
        for name in spec.fields {
            if *name == ELEMENTS_MARK {
                has_elements = true;
                place_elements(fields, &mut placed, &mut members);
            } else {
                place(name, fields, &mut placed, &mut members);
            }
        }
        push(&mut sections, spec.title, members);
    }
    if has_elements {
        let others = take_rest(fields, &mut placed, is_element);
        push(&mut sections, OTHER_ELEMENTS_TITLE, others);
    }
    let rest = take_rest(fields, &mut placed, |_| true);
    push(&mut sections, OTHER_TITLE, rest);
    sections
}

fn push(sections: &mut Vec<Section>, title: &str, members: Vec<usize>) {
    if !members.is_empty() {
        sections.push(Section {
            title: title.to_owned(),
            members,
        });
    }
}

fn place(name: &str, fields: &[FormField], placed: &mut [bool], members: &mut Vec<usize>) {
    let found = fields.iter().position(|field| field.name() == name);
    if let Some(index) = found.filter(|&index| !placed[index]) {
        placed[index] = true;
        members.push(index);
    }
}

/// The current state type's elements, then any other element the script sets.
fn place_elements(fields: &[FormField], placed: &mut [bool], members: &mut Vec<usize>) {
    for name in current_elements(fields) {
        place(name, fields, placed, members);
    }
    for field in fields {
        if is_element(field.name()) && !field.spec().value.is_empty() {
            place(field.name(), fields, placed, members);
        }
    }
}

fn take_rest(
    fields: &[FormField],
    placed: &mut [bool],
    wanted: impl Fn(&str) -> bool,
) -> Vec<usize> {
    let mut members = Vec::new();
    for (index, field) in fields.iter().enumerate() {
        if !placed[index] && wanted(field.name()) {
            placed[index] = true;
            members.push(index);
        }
    }
    members
}
