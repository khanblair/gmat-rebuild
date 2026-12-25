//! The first, cheap check of an Apply: a number field must hold a number or a
//! name, such as a variable. Range rules are the engine's, not the form's.

use crate::components::resource_form_model::{FieldKind, ResourceForm};

/// A message for each changed number field whose text can be neither.
pub(super) fn not_numbers(form: &ResourceForm) -> Vec<(String, String)> {
    form.fields()
        .iter()
        .filter(|field| field.is_modified())
        .filter(|field| matches!(field.spec().kind, FieldKind::Real | FieldKind::Integer))
        .filter(|field| !is_number_or_name(field.value().trim()))
        .map(|field| {
            let message = format!("{} is not a number.", field.value().trim());
            (field.name().to_owned(), message)
        })
        .collect()
}

/// Empty text passes: the write itself decides what an empty value means.
fn is_number_or_name(text: &str) -> bool {
    if text.is_empty() || text.parse::<f64>().is_ok() {
        return true;
    }
    text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.(), ".contains(c))
}

#[cfg(test)]
mod tests {
    use super::is_number_or_name;

    #[test]
    fn numbers_and_names_pass_and_other_text_does_not() {
        for text in ["850", "-1", "1.5e-3", "+4", "", "Mass_1", "Sat.DryMass"] {
            assert!(is_number_or_name(text), "{text}");
        }
        for text in ["850x", "8 5", "1,5", "--2", "[1 2]", "'850'"] {
            assert!(!is_number_or_name(text), "{text}");
        }
    }
}
