//! The names the script editor may complete: resource type names after `Create`, and field
//! names after `Name.`. They come from the engine's describe catalog, the one the resource
//! panel asks for. Without a catalog the editor offers nothing.

use ui::components::CompletionSource;

use crate::resource_catalog::{CatalogState, RESOURCE_TYPES, addable_types_for};
use crate::resource_ops::ResourceRecord;
use crate::shell::MainWindow;

/// The engine's type name for a script resource name. Propagator is PropSetup in the engine.
pub(crate) fn engine_type_name(script_name: &str) -> &str {
    RESOURCE_TYPES
        .iter()
        .find(|(script, _)| *script == script_name)
        .map_or(script_name, |(_, engine)| *engine)
}

/// The completion names for the open mission's resources. Empty unless the catalog is ready.
/// Types after `Create` are the add menu's script names, so the engine's internal names
/// (PropSetup) are never offered.
pub(crate) fn completion_names(
    state: &CatalogState,
    records: &[ResourceRecord],
) -> CompletionSource {
    let CatalogState::Ready(catalog) = state else {
        return CompletionSource::default();
    };
    let types = addable_types_for(state)
        .into_iter()
        .flat_map(|(_, names)| names)
        .collect();
    records
        .iter()
        .fold(CompletionSource::new(types), |source, record| {
            let engine = engine_type_name(&record.type_name);
            match catalog.fields(engine) {
                Some(fields) => {
                    let names = fields.iter().map(|field| field.name.clone()).collect();
                    source.with_fields(record.name.clone(), names)
                }
                None => source,
            }
        })
}

#[cfg(test)]
#[path = "script_completion_tests.rs"]
mod tests;

impl MainWindow {
    /// Gives the script editor the names for the current catalog and resources. Called when
    /// either changes. It starts no engine call.
    pub(crate) fn push_completion_names(&self, cx: &mut gpui_kit::Context<Self>) {
        let source = completion_names(&self.resource_book.catalog, &self.resource_book.records);
        // The mission's names belong to the mission's pane. A file tab gets none.
        self.mission_pane
            .update(cx, |pane, cx| pane.set_completion_source(source, cx));
    }
}
