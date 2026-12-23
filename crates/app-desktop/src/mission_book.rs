//! State of the Mission tree and command panel: the open mission's listing, the notice line, the
//! action error of the last write and the action error of each command. The file work runs in
//! `mission_ops`; the event handling and writes are in `mission_events`.

use std::collections::BTreeMap;

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement, Styled, Subscription, Task, Window,
    component::{ActiveTheme as _, resizable_panel, v_flex, v_resizable},
    div,
};
use ui::components::{
    CommandPanel, CommandPanelEvent, MissionTree, MissionTreeEvent, panel_header,
};

use crate::mission_ops::{Listing, PathErrors};
use crate::resource_book::NO_MISSION;
use crate::shell::MainWindow;
use crate::summary_book::{SummaryBook, render_summary_panel};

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
    /// The command summary panel, shown under the tree and the panel while it is open.
    pub(crate) summary: SummaryBook,
    _subs: Vec<Subscription>,
}

impl MissionBook {
    /// Creates the tree and the panel, and routes their events to the window.
    pub(crate) fn new(window: &mut Window, cx: &mut Context<MainWindow>) -> Self {
        let tree = cx.new(|cx| MissionTree::new(window, cx));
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
        Self {
            tree,
            panel,
            section_focus: cx.focus_handle(),
            listing: Listing::default(),
            notice: Some(NO_MISSION.to_string()),
            read_only_notice: None,
            errors: BTreeMap::new(),
            action_error: None,
            generation: 0,
            mission_epoch: 0,
            busy: false,
            write_task: None,
            list_task: None,
            summary: SummaryBook::new(window, cx),
            _subs: vec![tree_sub, panel_sub],
        }
    }
}

/// Renders the Mission section: its header, the notice lines, the command tree and the command
/// panel. The tree and the panel share the section with a splitter.
pub(crate) fn render_mission_section(
    view: &MainWindow,
    cx: &Context<MainWindow>,
) -> impl IntoElement {
    let book = &view.mission_book;
    let muted = cx.theme().muted_foreground;
    let notices = book
        .notice
        .clone()
        .into_iter()
        .map(|message| {
            div()
                .px_2()
                .py_1()
                .text_sm()
                .text_color(muted)
                .child(message)
        })
        .chain(book.read_only_notice.clone().into_iter().map(|message| {
            div()
                .px_2()
                .py_1()
                .text_sm()
                .text_color(muted)
                .child(message)
        }))
        .chain(book.action_error.clone().into_iter().map(|message| {
            div()
                .px_2()
                .py_1()
                .text_sm()
                .text_color(cx.theme().danger)
                .child(message)
        }));
    let tree: AnyElement = div()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .child(book.tree.clone())
        .into_any_element();
    let panel: AnyElement = div()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .child(book.panel.clone())
        .into_any_element();
    let split = v_resizable("mission-split")
        .child(resizable_panel().child(tree))
        .child(resizable_panel().child(panel));
    let split = if book.summary.open {
        split.child(resizable_panel().child(render_summary_panel(&book.summary)))
    } else {
        split
    };
    v_flex()
        .size_full()
        .min_h_0()
        .track_focus(&book.section_focus)
        .child(panel_header("Mission", None, cx))
        .children(notices)
        .child(div().flex_1().min_h_0().overflow_hidden().child(split))
}
