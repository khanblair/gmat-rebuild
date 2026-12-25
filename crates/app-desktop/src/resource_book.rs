//! The resource tree and property panel of the main window, and the state they show: the open
//! mission's resources, the notice line and the message of each failed tree action. The file
//! work runs in `resource_ops`; the event handling and writes are in `resource_events`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, IntoElement, ParentElement, Styled,
    Subscription, Task, Window, component::v_flex,
};
use ui::components::{
    ResourcePanel, ResourcePanelEvent, ResourceTree, ResourceTreeEvent, outline_empty_line,
};

use app_core::engine_catalog::Catalog;

use crate::resource_catalog::{CatalogState, addable_types_for};
use crate::resource_events::hold::{Apply, Unwritten};
use crate::resource_ops::{ResourceRecord, tree_items};
use crate::shell::MainWindow;
use crate::ui_settings::{self, ScriptNameDisplay, ThemeChoice};

/// The notice shown when no mission is open.
pub(crate) const NO_MISSION: &str = "No mission is open.";

/// State of the Resources tree and the property panel.
pub(crate) struct ResourceBook {
    pub(crate) tree: Entity<ResourceTree>,
    pub(crate) panel: Entity<ResourcePanel>,
    /// Tracked on the Resources section's root, so focus anywhere in the section, search and
    /// filters included, maps to its help page. It is not a Tab stop.
    pub(crate) section_focus: FocusHandle,
    /// The open mission's resources, as the last read set them.
    pub(crate) records: Vec<ResourceRecord>,
    /// Why the tree is empty or incomplete, such as no mission or a mission that does not parse.
    pub(crate) notice: Option<String>,
    /// The message of the last failed tree action, by resource name. Cleared by a good write.
    pub(crate) item_errors: BTreeMap<String, String>,
    /// Counts reloads. A reply from an older reload is dropped.
    pub(crate) generation: u64,
    /// Counts mission changes. A reply from an older mission is dropped.
    pub(crate) mission_epoch: u64,
    /// The mission epoch the panel's form was loaded for. A field write needs it to match.
    pub(crate) form_epoch: u64,
    /// A write is running. A second write waits for the user to try again.
    pub(crate) busy: bool,
    /// The Apply the window is waiting for. The page stays locked while this is set.
    pub(crate) applying: Option<Apply>,
    /// A read was asked for during a write, so one runs when the write ends.
    pub(crate) reload_wanted: bool,
    /// Typed values to put back after the next read of the page.
    pub(crate) unwritten: Option<Unwritten>,
    /// The resource of the last write and what to say about it under its page's header.
    pub(crate) write_note: Option<(String, String)>,
    pub(crate) write_task: Option<Task<()>>,
    pub(crate) list_task: Option<Task<()>>,
    pub(crate) detail_task: Option<Task<()>>,
    /// The engine catalog for the open mission's session.
    pub(crate) catalog: CatalogState,
    pub(crate) catalog_task: Option<Task<()>>,
    /// When a field shows its script name. Saved in `ui-settings.json`.
    pub(crate) script_names: ScriptNameDisplay,
    /// The app theme: System, Light or Dark. Saved in `ui-settings.json` with the setting above.
    pub(crate) theme: ThemeChoice,
    /// Where the display settings are saved. `None` in tests, so no test touches the home folder.
    pub(crate) ui_settings_path: Option<PathBuf>,
    /// The resource the user picked while the panel held typed values that are not applied.
    /// It is selected once the user applies or discards those values.
    pub(crate) pending_select: Option<String>,
    _subs: Vec<Subscription>,
}

impl ResourceBook {
    /// Creates the tree and the panel, and routes their events to the window.
    pub(crate) fn new(window: &mut Window, cx: &mut Context<MainWindow>) -> Self {
        let tree = cx.new(|cx| {
            ResourceTree::new(window, cx)
                .without_search_box()
                .embedded()
        });
        let panel = cx.new(|cx| ResourcePanel::new(window, cx));
        let tree_sub = cx.subscribe_in(
            &tree,
            window,
            |this, _, event: &ResourceTreeEvent, window, cx| {
                this.on_tree_event(event.clone(), window, cx);
            },
        );
        let panel_sub = cx.subscribe_in(
            &panel,
            window,
            |this, _, event: &ResourcePanelEvent, window, cx| {
                this.on_panel_event(event.clone(), window, cx);
            },
        );
        let ui_settings_path = ui_settings::default_path();
        let saved = ui_settings_path
            .as_deref()
            .and_then(|path| ui_settings::load(path).ok())
            .unwrap_or_default();
        Self {
            tree,
            panel,
            section_focus: cx.focus_handle(),
            script_names: saved.script_names,
            theme: saved.theme,
            ui_settings_path,
            pending_select: None,
            records: Vec::new(),
            notice: Some(NO_MISSION.to_string()),
            item_errors: BTreeMap::new(),
            generation: 0,
            mission_epoch: 0,
            form_epoch: 0,
            busy: false,
            applying: None,
            reload_wanted: false,
            unwritten: None,
            write_note: None,
            write_task: None,
            list_task: None,
            detail_task: None,
            catalog: CatalogState::NotLoaded,
            catalog_task: None,
            _subs: vec![tree_sub, panel_sub],
        }
    }

    /// The record with this name, if the mission declares it.
    pub(crate) fn record(&self, name: &str) -> Option<&ResourceRecord> {
        self.records.iter().find(|record| record.name == name)
    }

    /// Puts the records and the item errors into the tree.
    pub(crate) fn push_tree(&self, cx: &mut App) {
        let items = tree_items(&self.records, &self.item_errors);
        self.tree.update(cx, |tree, cx| {
            tree.set_resources(items, addable_types_for(&self.catalog), cx)
        });
    }
}

/// Renders the Resources section's body: the notice line and the tree. The outline draws the
/// header.
pub(crate) fn render_resources_body(view: &MainWindow, cx: &App) -> impl IntoElement {
    let book = &view.resource_book;
    let notice = book
        .notice
        .clone()
        .map(|message| outline_empty_line(message, cx));
    v_flex().w_full().children(notice).child(book.tree.clone())
}

impl MainWindow {
    /// The engine's describe catalog, once the session has answered.
    pub(crate) fn engine_catalog(&self) -> Option<&Catalog> {
        match &self.resource_book.catalog {
            CatalogState::Ready(catalog) => Some(catalog),
            _ => None,
        }
    }
}
