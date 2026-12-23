//! Builds the property panel's fields from the engine's describe catalog. Every field the
//! engine lists for the resource's type is shown with its engine type; the script's value is
//! shown where the script sets it. A script field the engine does not list stays as text.

use std::sync::Arc;

use app_core::engine_catalog::{Catalog, CatalogError};
use engine_protocol::ResourceField;
use ui::components::{FieldKind, FieldSpec, ResourceGroup};

use crate::resource_ops::{ResourceDetail, addable_types, group_for_type, unique_fields};

/// What the window knows about the engine's describe catalog.
#[derive(Clone, Debug, Default)]
pub(crate) enum CatalogState {
    /// Not asked yet, or the last ask failed and may be asked again.
    #[default]
    NotLoaded,
    /// The answer, kept until the mission's session changes.
    Ready(Arc<Catalog>),
    /// No engine is configured. The panel keeps the script-only view.
    NotConfigured,
    /// The engine could not describe itself. The message is shown.
    Failed(String),
}

impl CatalogState {
    /// Maps an answer from the session to a state.
    pub(crate) fn from_answer(answer: Result<Arc<Catalog>, CatalogError>) -> Self {
        match answer {
            Ok(catalog) => Self::Ready(catalog),
            Err(CatalogError::NotConfigured) => Self::NotConfigured,
            Err(err) => Self::Failed(err.to_string()),
        }
    }

    /// True when a describe call is already settled, so none is needed.
    pub(crate) const fn settled(&self) -> bool {
        matches!(self, Self::Ready(_) | Self::NotConfigured)
    }
}

/// The add menu's types. From the catalog when it is ready, grouped as the tree groups them.
/// Without a catalog it keeps the built-in table.
pub(crate) fn addable_types_for(state: &CatalogState) -> Vec<(ResourceGroup, Vec<String>)> {
    let CatalogState::Ready(catalog) = state else {
        return addable_types();
    };
    let mut groups: Vec<(ResourceGroup, Vec<String>)> = Vec::new();
    for frame in catalog.resource_types() {
        let group = group_for_type(&frame.name);
        match groups.iter_mut().find(|(known, _)| *known == group) {
            Some((_, types)) => types.push(frame.name.clone()),
            None => groups.push((group, vec![frame.name.clone()])),
        }
    }
    groups
}

/// The panel fields for one resource: the engine's fields for its type, then any script field
/// the engine does not list. A resource from an include file is read only.
pub(crate) fn engine_field_specs(
    engine_fields: &[ResourceField],
    detail: &ResourceDetail,
) -> Vec<FieldSpec> {
    let from_include = detail.record.include.is_some();
    let mut specs: Vec<FieldSpec> = engine_fields
        .iter()
        .map(|field| FieldSpec {
            name: field.name.clone(),
            kind: FieldKind::from_engine_type(&field.field_type),
            value: script_value(detail, &field.name),
            allowed: Vec::new(),
            unit: None,
            read_only: from_include || field.read_only.unwrap_or(false),
            default: field.default.clone(),
        })
        .collect();
    for field in unique_fields(&detail.fields) {
        if !engine_fields.iter().any(|engine| engine.name == field.path) {
            specs.push(FieldSpec {
                name: field.path,
                kind: FieldKind::Text,
                value: field.value,
                allowed: Vec::new(),
                unit: None,
                read_only: from_include,
                default: None,
            });
        }
    }
    specs
}

/// The panel fields for a resource with the catalog. A type the catalog does not list gets the
/// script's fields only.
pub(crate) fn field_specs_for(state: &CatalogState, detail: &ResourceDetail) -> Vec<FieldSpec> {
    match state {
        CatalogState::Ready(catalog) => match catalog.fields(&detail.record.type_name) {
            Some(fields) => engine_field_specs(fields, detail),
            None => crate::resource_ops::field_specs(detail),
        },
        _ => crate::resource_ops::field_specs(detail),
    }
}

/// The value the script sets for `name` last, or an empty text when the script does not set it.
fn script_value(detail: &ResourceDetail, name: &str) -> String {
    detail
        .fields
        .iter()
        .rev()
        .find(|field| field.path == name)
        .map(|field| field.value.clone())
        .unwrap_or_default()
}
