//! The names the script editor may complete: resource type names after `Create`, and field
//! names after `Name.`. They come from the engine's describe catalog, the one the resource
//! panel asks for. Without a catalog the editor offers nothing.

use ui::components::CompletionSource;

use crate::resource_catalog::CatalogState;
use crate::resource_ops::ResourceRecord;
use crate::shell::MainWindow;

/// The completion names for the open mission's resources. Empty unless the catalog is ready.
pub(crate) fn completion_names(
    state: &CatalogState,
    records: &[ResourceRecord],
) -> CompletionSource {
    let CatalogState::Ready(catalog) = state else {
        return CompletionSource::default();
    };
    let types = catalog
        .resource_types()
        .iter()
        .map(|frame| frame.name.clone())
        .collect();
    records
        .iter()
        .fold(
            CompletionSource::new(types),
            |source, record| match catalog.fields(&record.type_name) {
                Some(fields) => {
                    let names = fields.iter().map(|field| field.name.clone()).collect();
                    source.with_fields(record.name.clone(), names)
                }
                None => source,
            },
        )
}

impl MainWindow {
    /// Gives the script editor the names for the current catalog and resources. Called when
    /// either changes. It starts no engine call.
    pub(crate) fn push_completion_names(&self, cx: &mut gpui_kit::Context<Self>) {
        let source = completion_names(&self.resource_book.catalog, &self.resource_book.records);
        self.script_pane
            .update(cx, |pane, cx| pane.set_completion_source(source, cx));
    }
}
