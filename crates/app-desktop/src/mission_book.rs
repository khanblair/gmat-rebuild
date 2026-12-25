//! State of the Mission tree and command panel: the open mission's listing, the notice line, the
//! action error of the last write and the action error of each command. The file work runs in
//! `mission_ops`; the event handling and writes are in `mission_events`.

use std::collections::BTreeMap;

use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, IntoElement, ParentElement, Styled,
    Subscription, Task, Window,
    component::{ActiveTheme as _, v_flex},
};
use ui::components::{
    CommandPanel, CommandPanelEvent, MissionTree, MissionTreeEvent, outline_empty_line,
};

use crate::mission_ops::{Listing, PathErrors};
use crate::resource_book::NO_MISSION;
use crate::shell::MainWindow;
use crate::summary_book::SummaryBook;

/// State of the Mission tree and the command panel.
pub(crate) struct MissionBook {
    pub(crate) tree: Entity<MissionTree>,
    pub(crate) panel: Entity<CommandPanel>,
    /// Tracked on the Mission section's root, so focus anywhere in the section, search and
    /// filters included, maps to its help page. It is not a Tab stop.
    pub(crate) section_focus: FocusHandle,
    /// The open mission's commands and the digest that the next write must quote.
    pub(crate) listing: Listing,
    /// Why the tree is empty, such as no mission or a mission that does not parse.
    pub(crate) notice: Option<String>,
    /// Why the selected command is read only, such as a shared line. `None` when it can be edited.
    pub(crate) read_only_notice: Option<String>,
    /// The command panel is closed until a command is selected again.
    pub(crate) panel_closed: bool,
    /// The message of the last failed write for a command, by its tree path. Cleared by a good write.
    pub(crate) errors: PathErrors,
    /// The message of the last failed write that has no command row, such as an append. Cleared by
    /// a good write.
    pub(crate) action_error: Option<String>,
    /// Counts reloads. A reply from an older reload is dropped.
    pub(crate) generation: u64,
    /// Counts mission changes. A reply from an older mission is dropped.
    pub(crate) mission_epoch: u64,
    /// A write is running. A second write waits for the user to try again.
    pub(crate) busy: bool,
    pub(crate) write_task: Option<Task<()>>,
    pub(crate) list_task: Option<Task<()>>,
    /// The command summary. It is drawn in the summary tab while that tab is open.
    pub(crate) summary: SummaryBook,
    _subs: Vec<Subscription>,
}

impl MissionBook {
    /// Creates the tree and the panel, and routes their events to the window.
    pub(crate) fn new(window: &mut Window, cx: &mut Context<MainWindow>) -> Self {
        let tree = cx.new(|cx| MissionTree::new(window, cx).without_controls().embedded());
        let panel = cx.new(|cx| CommandPanel::new(window, cx));
        let tree_sub = cx.subscribe_in(
            &tree,
            window,
            |this, _, event: &MissionTreeEvent, window, cx| {
                this.on_mission_tree_event(event.clone(), window, cx);
            },
        );
        let panel_sub = cx.subscribe_in(
            &panel,
            window,
            |this, _, event: &CommandPanelEvent, window, cx| {
                this.on_command_panel_event(event.clone(), window, cx);
            },
        );
        // The outline shows the command panel while a command is selected, so it redraws on a
        // selection change.
        let observe_sub = cx.observe(&tree, |_, _, cx| cx.notify());
        Self {
            tree,
            panel,
            section_focus: cx.focus_handle(),
            listing: Listing::default(),
            notice: Some(NO_MISSION.to_string()),
            read_only_notice: None,
            panel_closed: false,
            errors: BTreeMap::new(),
            action_error: None,
            generation: 0,
            mission_epoch: 0,
            busy: false,
            write_task: None,
            list_task: None,
            summary: SummaryBook::new(window, cx),
            _subs: vec![tree_sub, panel_sub, observe_sub],
        }
    }
}

/// Renders the Mission section's body: the notice lines and the command tree. The outline draws
/// the header. The command panel shows under the outline; the summary is a document tab.
pub(crate) fn render_mission_body(view: &MainWindow, cx: &App) -> impl IntoElement {
    let book = &view.mission_book;
    let danger = cx.theme().danger;
    let notices = book
        .notice
        .clone()
        .into_iter()
        .chain(book.read_only_notice.clone())
        .map(|message| outline_empty_line(message, cx))
        .chain(
            book.action_error
                .clone()
                .map(|message| outline_empty_line(message, cx).text_color(danger)),
        );
    // With no mission open the notice says so, and the tree would only offer an add button that
    // cannot work.
    let no_mission = book.notice.as_deref() == Some(NO_MISSION);
    let tree =
        (!no_mission || !book.tree.read(cx).commands().is_empty()).then(|| book.tree.clone());
    v_flex().w_full().children(notices).children(tree)
}
