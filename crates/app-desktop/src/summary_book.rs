//! State of the command summary panel in the Mission section: the view, the coordinate system the
//! user chose, the command the panel shows, the last answer read and the read in progress. The
//! reads and the window's handling of them are in `summary_wiring`.

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, IntoElement as _, ParentElement, Styled,
    Subscription, Task, Window, div,
};
use ui::components::{CommandSummaryEvent, CommandSummaryView};

use crate::shell::MainWindow;
use crate::summary_ops::{DEFAULT_COORDINATE_SYSTEM, SummaryAnswer};

/// State of the command summary panel.
pub(crate) struct SummaryBook {
    pub(crate) view: Entity<CommandSummaryView>,
    /// The coordinate system the user chose. Starts at the default.
    pub(crate) coordinate_system: String,
    /// Whether the panel is open in the Mission section.
    pub(crate) open: bool,
    /// Tree path of the command the panel shows. `None` when no command is selected.
    pub(crate) selected: Option<Vec<usize>>,
    /// The last answer read. Kept while the run and the coordinate system stay the same.
    pub(crate) answer: Option<SummaryAnswer>,
    /// Counts reads. A reply from an older read is dropped.
    pub(crate) generation: u64,
    pub(crate) task: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

impl SummaryBook {
    /// Creates the view and routes its coordinate system choices to the window.
    pub(crate) fn new(window: &mut Window, cx: &mut Context<MainWindow>) -> Self {
        let view = cx.new(|cx| CommandSummaryView::new(window, cx));
        let view_sub = cx.subscribe_in(
            &view,
            window,
            |this, _, event: &CommandSummaryEvent, window, cx| {
                this.summary_coordinate_chosen(event.clone(), window, cx);
            },
        );
        Self {
            view,
            coordinate_system: DEFAULT_COORDINATE_SYSTEM.to_owned(),
            open: false,
            selected: None,
            answer: None,
            generation: 0,
            task: None,
            _subs: vec![view_sub],
        }
    }
}

/// Renders the summary panel. The Mission section shows it as a split panel while it is open.
pub(crate) fn render_summary_panel(book: &SummaryBook) -> AnyElement {
    div()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .child(book.view.clone())
        .into_any_element()
}
