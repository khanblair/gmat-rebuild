//! The sidebar outline: one search box, then four foldable sections in one column (Resources,
//! Mission sequence, Output, Files). A section is as tall as its content needs. When the open
//! sections do not all fit, they share the height and each scrolls on its own. Folding state and
//! the search text live in `OutlineState`.

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement,
    StatefulInteractiveElement as _, Styled, Subscription, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Icon, h_flex,
        input::{InputEvent, InputState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ui::components::{
    ADD_LIST_HEIGHT, ADD_LIST_MIN_HEIGHT, mission_append_button, mission_filter_button,
    resource_add_button,
};
use ui::tokens::{CONTROL_HEIGHT, ROW_HEIGHT, SPACE_2, TYPE_LABEL_SIZE};

use crate::mission_book::render_mission_body;
use crate::panels::outline_search::search_box;
use crate::panels::workspace_files_panel::{
    matching_file_count, open_folder_button, render_files_body,
};
use crate::resource_book::render_resources_body;
use crate::shell::MainWindow;

/// The four sections, top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Resources,
    Mission,
    Output,
    Files,
}

impl Section {
    const COUNT: usize = 4;

    pub(crate) fn index(self) -> usize {
        match self {
            Self::Resources => 0,
            Self::Mission => 1,
            Self::Output => 2,
            Self::Files => 3,
        }
    }

    /// The key that names the section's element ids, such as `files-section`.
    const fn key(self) -> &'static str {
        match self {
            Self::Resources => "resources",
            Self::Mission => "mission",
            Self::Output => "output",
            Self::Files => "files",
        }
    }

    const fn title(self) -> &'static str {
        match self {
            Self::Resources => "Resources",
            Self::Mission => "Mission sequence",
            Self::Output => "Output",
            Self::Files => "Files",
        }
    }
}

/// Which sections are open, the focus handle of each header, and the one search box.
pub(crate) struct OutlineState {
    /// Files starts folded; the others start open.
    open: [bool; Section::COUNT],
    headers: [FocusHandle; Section::COUNT],
    /// The search box above the sections. Its text filters every section.
    pub(crate) search: Entity<InputState>,
    /// The search text, as the box last reported it. Blank shows everything.
    pub(crate) query: String,
    _search_sub: Subscription,
}

impl OutlineState {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<MainWindow>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let search_sub = cx.subscribe_in(
            &search,
            window,
            |this: &mut MainWindow, entity, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = entity.read(cx).value().to_string();
                    this.set_outline_query(text, cx);
                }
            },
        );
        Self {
            open: [true, true, true, false],
            headers: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            search,
            query: String::new(),
            _search_sub: search_sub,
        }
    }

    /// Whether the section draws its body: it is unfolded, or a search is set and it holds a
    /// match.
    pub(crate) fn shows_body(&self, section: Section, rows: usize) -> bool {
        self.open[section.index()] || (rows > 0 && !self.query.trim().is_empty())
    }

    /// The focus handle of the section's header. Return or Space on it folds or unfolds the section.
    pub(crate) fn header_focus(&self, section: Section) -> &FocusHandle {
        &self.headers[section.index()]
    }

    /// The sidebar search text. Blank when nothing is searched.
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// The focus handle of the search box.
    pub(crate) fn search_focus(&self, cx: &App) -> FocusHandle {
        self.search.read(cx).focus_handle(cx)
    }

    /// Whether the keyboard is in the search box.
    pub(crate) fn search_focused(&self, window: &Window, cx: &App) -> bool {
        self.search_focus(cx).is_focused(window)
    }
}

impl MainWindow {
    /// Folds an open section or unfolds a folded one.
    pub(crate) fn outline_toggle(&mut self, section: Section, cx: &mut Context<Self>) {
        let slot = &mut self.part_focus.outline.open[section.index()];
        *slot = !*slot;
        cx.notify();
    }
}

/// Header height, in px. The header is one control high.
const HEADER: f32 = CONTROL_HEIGHT;
/// Rows a section always has room for, so its controls and some rows stay in view.
const MIN_ROWS: usize = 3;

/// One section as the outline lays it out.
struct Part<'a> {
    section: Section,
    /// Tracked on the section's root, so focus anywhere in it maps to its help page.
    focus: Option<&'a FocusHandle>,
    /// Drawn at the right of the header, after the title, in order.
    trailing: Vec<AnyElement>,
    /// Rows the body holds now.
    rows: usize,
    /// Height the body needs above its rows. The trees draw no search of their own here, so only
    /// Files, with its status line, needs any.
    chrome: f32,
    /// The body's type list for adding is open.
    adding: bool,
}

/// The height a section asks for and the least it may shrink to, in px. An open add list takes
/// the place of the rows the section would otherwise keep in view.
fn section_bounds(part: &Part<'_>) -> (f32, f32) {
    let rows = part.rows.max(MIN_ROWS) as f32 * ROW_HEIGHT;
    let top = HEADER + part.chrome;
    if part.adding {
        (top + ADD_LIST_HEIGHT + rows, top + ADD_LIST_MIN_HEIGHT)
    } else {
        (top + rows, top + MIN_ROWS as f32 * ROW_HEIGHT)
    }
}

/// Rows each section shows now, after the search: Resources, Mission, Output, Files.
pub(crate) fn section_rows(view: &MainWindow, cx: &App) -> [usize; Section::COUNT] {
    [
        view.resource_book.tree.read(cx).rows().len(),
        view.mission_book.tree.read(cx).rows().len(),
        view.output_tree().read(cx).rows().len(),
        matching_file_count(view),
    ]
}

/// The clickable title of a header: the disclosure chevron and the section name.
fn header_toggle(section: Section, open: bool, cx: &Context<MainWindow>) -> impl IntoElement {
    let theme = cx.theme();
    let chevron = if open {
        LucideIcon::ChevronDown
    } else {
        LucideIcon::ChevronRight
    };
    h_flex()
        .id(format!("{}-section-toggle", section.key()))
        .test_support()
        .flex_1()
        .min_w_0()
        .h_full()
        .items_center()
        .gap(px(SPACE_2))
        .px(px(SPACE_2))
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| this.outline_toggle(section, cx)))
        .child(Icon::new(chevron).text_color(theme.muted_foreground))
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .truncate()
                .child(section.title()),
        )
}

/// The header row: the toggle, then the trailing controls. Return or Space on the focused header
/// folds or unfolds the section.
fn section_header(
    state: &OutlineState,
    section: Section,
    open: bool,
    trailing: Vec<AnyElement>,
    cx: &Context<MainWindow>,
) -> AnyElement {
    let theme = cx.theme().clone();
    let focus = state.header_focus(section).clone();
    h_flex()
        .id(format!("{}-section-header", section.key()))
        .test_support()
        .track_focus(&focus)
        .tab_stop(true)
        .focus_visible(|style| style.border_2().border_color(theme.ring))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            // Keys for a button inside the header belong to that button.
            let ours = matches!(event.keystroke.key.as_str(), "enter" | "space");
            if ours && focus.is_focused(window) {
                this.outline_toggle(section, cx);
                cx.stop_propagation();
            }
        }))
        .w_full()
        .h(px(HEADER))
        .flex_shrink_0()
        .items_center()
        .bg(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .child(header_toggle(section, open, cx))
        .children(trailing)
        .into_any_element()
}

/// One section: its header, and its body while it is open. An open section is as tall as its
/// rows need, and it shrinks to its minimum when the outline is short.
fn section_element(
    state: &OutlineState,
    part: Part<'_>,
    body: impl FnOnce() -> AnyElement,
    cx: &Context<MainWindow>,
) -> AnyElement {
    let open = state.shows_body(part.section, part.rows);
    let (basis, min) = section_bounds(&part);
    let root = v_flex()
        .id(format!("{}-section", part.section.key()))
        .test_support()
        .min_w_0()
        .overflow_hidden()
        .when_some(part.focus, |this, focus| this.track_focus(focus));
    let root = if open {
        root.flex_shrink(1.0).flex_basis(px(basis)).min_h(px(min))
    } else {
        root.flex_none()
    };
    let header = section_header(state, part.section, open, part.trailing, cx);
    root.child(header)
        .when(open, |this| {
            this.child(div().flex_1().min_h_0().overflow_hidden().child(body()))
        })
        .into_any_element()
}

/// The body of a section, or a short "No matches" line when a search is set and the section has
/// no row to show.
fn section_body(
    query: &str,
    rows: usize,
    body: impl FnOnce() -> AnyElement,
    cx: &App,
) -> AnyElement {
    if query.trim().is_empty() || rows > 0 {
        return body();
    }
    div()
        .px_2()
        .py_1()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child("No matches")
        .into_any_element()
}

/// The output tree, as the Output section's body.
fn render_output_body(view: &MainWindow) -> AnyElement {
    div()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .child(view.output_tree().clone())
        .into_any_element()
}

/// The Resources part. Its header holds the "+" that adds a resource, then the compact layout's
/// close button.
fn resources_part<'a>(
    view: &'a MainWindow,
    close: Option<AnyElement>,
    rows: usize,
    cx: &App,
) -> Part<'a> {
    let mut trailing = vec![resource_add_button(&view.resource_book.tree).into_any_element()];
    trailing.extend(close);
    Part {
        section: Section::Resources,
        focus: Some(&view.resource_book.section_focus),
        trailing,
        rows,
        chrome: 0.0,
        adding: view.resource_book.tree.read(cx).is_adding(),
    }
}

/// The Mission sequence part. Its header holds the filter menu for categories, then the "+" that
/// appends a command.
fn mission_part<'a>(view: &'a MainWindow, rows: usize, cx: &App) -> Part<'a> {
    Part {
        section: Section::Mission,
        focus: Some(&view.mission_book.section_focus),
        trailing: vec![
            mission_filter_button(&view.mission_book.tree, cx).into_any_element(),
            mission_append_button(&view.mission_book.tree, cx).into_any_element(),
        ],
        rows,
        chrome: 0.0,
        adding: view.mission_book.tree.read(cx).adding().is_some(),
    }
}
/// The Resources section: its body is the notice and the tree, or a "No matches" line.
fn resources_section(
    view: &MainWindow,
    state: &OutlineState,
    close: Option<AnyElement>,
    rows: usize,
    cx: &Context<MainWindow>,
) -> AnyElement {
    let query = state.query().to_owned();
    section_element(
        state,
        resources_part(view, close, rows, cx),
        || {
            section_body(
                &query,
                rows,
                || render_resources_body(view, cx).into_any_element(),
                cx,
            )
        },
        cx,
    )
}

/// The Mission sequence section: its body is the notice and the tree, or a "No matches" line.
fn mission_section(
    view: &MainWindow,
    state: &OutlineState,
    rows: usize,
    cx: &Context<MainWindow>,
) -> AnyElement {
    let query = state.query().to_owned();
    section_element(
        state,
        mission_part(view, rows, cx),
        || {
            section_body(
                &query,
                rows,
                || render_mission_body(view, cx).into_any_element(),
                cx,
            )
        },
        cx,
    )
}

/// The Output section: its body is the run tree, or a "No matches" line.
fn output_section(
    view: &MainWindow,
    state: &OutlineState,
    rows: usize,
    cx: &Context<MainWindow>,
) -> AnyElement {
    let query = state.query().to_owned();
    let output = Part {
        section: Section::Output,
        focus: Some(&view.part_focus.output),
        trailing: Vec::new(),
        rows,
        chrome: 0.0,
        adding: false,
    };
    section_element(
        state,
        output,
        || section_body(&query, rows, || render_output_body(view), cx),
        cx,
    )
}

/// The Files section, folded at first: its body is the file list, or a "No matches" line.
fn files_section(
    view: &MainWindow,
    state: &OutlineState,
    rows: usize,
    cx: &Context<MainWindow>,
) -> AnyElement {
    let query = state.query().to_owned();
    let files = Part {
        section: Section::Files,
        focus: None,
        trailing: vec![open_folder_button(view, cx).into_any_element()],
        rows,
        chrome: CONTROL_HEIGHT,
        adding: false,
    };
    section_element(
        state,
        files,
        || {
            section_body(
                &query,
                rows,
                || render_files_body(view, cx).into_any_element(),
                cx,
            )
        },
        cx,
    )
}

/// Renders the outline: the search box, then the four sections in one column, which scrolls only
/// when the open sections do not fit even at their least height. `close` is the compact layout's
/// close button, drawn in the Resources header.
pub(crate) fn render_outline(
    view: &MainWindow,
    close: Option<AnyElement>,
    cx: &Context<MainWindow>,
) -> impl IntoElement {
    let rows = section_rows(view, cx);
    let state = &view.part_focus.outline;
    v_flex()
        .id("outline-scroll")
        .test_support()
        .size_full()
        .min_h_0()
        .overflow_y_scroll()
        .child(search_box(state, cx))
        .child(resources_section(view, state, close, rows[0], cx))
        .child(mission_section(view, state, rows[1], cx))
        .child(output_section(view, state, rows[2], cx))
        .child(files_section(view, state, rows[3], cx))
}
