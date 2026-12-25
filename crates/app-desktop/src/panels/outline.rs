//! The sidebar outline: the search box, then one scrolling list of four foldable sections
//! (Resources, Mission sequence, Runs, Files), and the theme switch under it. Folding state, the
//! search text and the list's scroll position live in `OutlineState`.

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement, ScrollHandle,
    StatefulInteractiveElement as _, Styled, Subscription, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, h_flex,
        input::{InputEvent, InputState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ui::{
    components::{
        MissionCommand, mission_append_button, mission_filter_button, outline_empty_line,
        resource_add_button,
    },
    icons::Glyph,
    kit::OutlineScroll,
};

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
            Self::Output => "Runs",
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
    /// The list's scroll position. The trees read it to keep the keyboard row in view.
    scroll: ScrollHandle,
    _search_sub: Subscription,
}

impl OutlineState {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<MainWindow>) -> Self {
        let search = cx
            .new(|cx| InputState::new(window, cx).placeholder("Search resources, commands, runs"));
        let scroll = ScrollHandle::new();
        cx.set_global(OutlineScroll(scroll.clone()));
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
            scroll,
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

/// Height of a section header.
const HEADER: f32 = 26.0;

/// Rows each section shows now, after the search: Resources, Mission, Output, Files.
pub(crate) fn section_rows(view: &MainWindow, cx: &App) -> [usize; Section::COUNT] {
    [
        view.resource_book.tree.read(cx).rows().len(),
        view.mission_book.tree.read(cx).rows().len(),
        view.output_tree().read(cx).rows().len(),
        matching_file_count(view),
    ]
}

/// The number of commands, counting those inside blocks.
fn command_count(commands: &[MissionCommand]) -> usize {
    commands
        .iter()
        // A block counts its `End` line too.
        .map(|command| usize::from(command.is_branch) + 1 + command_count(&command.children))
        .sum()
}

/// What each header counts: resources, commands, runs and listed files.
fn section_counts(view: &MainWindow, cx: &App) -> [usize; Section::COUNT] {
    [
        view.resource_book.tree.read(cx).resources().len(),
        command_count(view.mission_book.tree.read(cx).commands()),
        view.output_tree().read(cx).run_count(),
        view.workspace
            .listing
            .as_ref()
            .map_or(0, |listing| listing.files.len()),
    ]
}

/// The clickable title of a header: the disclosure chevron and the section name.
fn header_toggle(section: Section, open: bool, cx: &Context<MainWindow>) -> impl IntoElement {
    let chevron = if open {
        Glyph::ChevronDown
    } else {
        Glyph::ChevronRight
    };
    h_flex()
        .id(format!("{}-section-toggle", section.key()))
        .test_support()
        .flex_1()
        .min_w_0()
        .h_full()
        .items_center()
        .gap(px(4.0))
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| this.outline_toggle(section, cx)))
        .child(chevron.icon(10.0))
        .child(div().truncate().child(section.title().to_uppercase()))
}

/// The header row: the toggle, the section's controls and its count. Return or Space on the
/// focused header folds or unfolds the section.
fn section_header(
    state: &OutlineState,
    part: Part,
    open: bool,
    cx: &Context<MainWindow>,
) -> AnyElement {
    let theme = cx.theme();
    let ring = theme.ring;
    let section = part.section;
    let focus = state.header_focus(section).clone();
    h_flex()
        .id(format!("{}-section-header", section.key()))
        .test_support()
        .track_focus(&focus)
        .tab_stop(true)
        .focus_visible(move |style| style.border_color(ring))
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
        .mt(px(6.0))
        .flex_shrink_0()
        .items_center()
        .gap(px(4.0))
        .px(px(5.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .text_size(px(13.0))
        .text_color(theme.foreground)
        .child(header_toggle(section, open, cx))
        .children(part.controls)
        .child(
            div()
                .flex_none()
                .pl(px(2.0))
                .font_weight(FontWeight::MEDIUM)
                .child(part.count.to_string()),
        )
        .into_any_element()
}

/// One section as the outline draws it.
struct Part<'a> {
    section: Section,
    /// Tracked on the section's root, so focus anywhere in it maps to its help page.
    focus: Option<&'a FocusHandle>,
    /// Drawn in the header before the count, in order.
    controls: Vec<AnyElement>,
    /// What the header counts.
    count: usize,
    /// Rows the body shows now.
    rows: usize,
}

/// One section: its header, and its body while it is open.
fn section_element(
    state: &OutlineState,
    part: Part<'_>,
    body: impl FnOnce() -> AnyElement,
    cx: &Context<MainWindow>,
) -> AnyElement {
    let open = state.shows_body(part.section, part.rows);
    let root = v_flex()
        .id(format!("{}-section", part.section.key()))
        .test_support()
        .w_full()
        .min_w_0()
        .flex_none()
        .when_some(part.focus, |this, focus| this.track_focus(focus));
    let header = section_header(state, part, open, cx);
    root.child(header)
        .when(open, |this| this.child(body()))
        .into_any_element()
}

/// The four sections.
fn sections(
    view: &MainWindow,
    rows: [usize; Section::COUNT],
    cx: &Context<MainWindow>,
) -> Vec<AnyElement> {
    let state = &view.part_focus.outline;
    let counts = section_counts(view, cx);
    let part = |section: Section, focus, controls| Part {
        section,
        focus,
        controls,
        count: counts[section.index()],
        rows: rows[section.index()],
    };
    let add = vec![resource_add_button(&view.resource_book.tree).into_any_element()];
    let mission_controls = vec![
        mission_filter_button(&view.mission_book.tree, cx).into_any_element(),
        mission_append_button(&view.mission_book.tree, cx).into_any_element(),
    ];
    let folder = vec![open_folder_button(view, cx).into_any_element()];
    vec![
        section_element(
            state,
            part(
                Section::Resources,
                Some(&view.resource_book.section_focus),
                add,
            ),
            || render_resources_body(view, cx).into_any_element(),
            cx,
        ),
        section_element(
            state,
            part(
                Section::Mission,
                Some(&view.mission_book.section_focus),
                mission_controls,
            ),
            || render_mission_body(view, cx).into_any_element(),
            cx,
        ),
        section_element(
            state,
            part(Section::Output, Some(&view.part_focus.output), Vec::new()),
            || view.output_tree().clone().into_any_element(),
            cx,
        ),
        section_element(
            state,
            part(Section::Files, None, folder),
            || render_files_body(view, cx).into_any_element(),
            cx,
        ),
    ]
}

/// Renders the outline: the search box and the scrolling list of sections.
pub(crate) fn render_outline(view: &MainWindow, cx: &Context<MainWindow>) -> impl IntoElement {
    let rows = section_rows(view, cx);
    let state = &view.part_focus.outline;
    let query = state.query().trim();
    let nothing = (!query.is_empty() && rows.iter().all(|count| *count == 0))
        .then(|| outline_empty_line(format!("No match for \"{query}\""), cx));
    v_flex()
        .size_full()
        .min_h_0()
        .child(search_box(state, cx))
        .child(
            div()
                .id("outline-scroll")
                .test_support()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&state.scroll)
                .px(px(6.0))
                .pb(px(8.0))
                .children(sections(view, rows, cx))
                .children(nothing),
        )
}
