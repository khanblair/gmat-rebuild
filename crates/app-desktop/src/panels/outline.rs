//! The sidebar outline: four foldable sections in one column (Resources, Mission sequence, Output,
//! Files). A section is as tall as its content needs. When the open sections do not all fit, they
//! share the height and each scrolls on its own. Folding state lives in `OutlineState`.

use gpui_kit::{
    AnyElement, App, Context, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement, StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    assets::IconName as LucideIcon,
    component::{ActiveTheme as _, Icon, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};
use ui::components::{
    ADD_LIST_HEIGHT, ADD_LIST_MIN_HEIGHT, mission_append_button, resource_add_button,
};
use ui::tokens::{CONTROL_HEIGHT, ROW_HEIGHT, SPACE_2, TYPE_LABEL_SIZE};

use crate::mission_book::render_mission_body;
use crate::panels::workspace_files_panel::{open_folder_button, render_files_body};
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

    fn index(self) -> usize {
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

/// Which sections are open, and the focus handle of each header.
pub(crate) struct OutlineState {
    /// Files starts folded; the others start open.
    open: [bool; Section::COUNT],
    headers: [FocusHandle; Section::COUNT],
}

impl OutlineState {
    pub(crate) fn new(cx: &App) -> Self {
        Self {
            open: [true, true, true, false],
            headers: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
        }
    }

    pub(crate) fn is_open(&self, section: Section) -> bool {
        self.open[section.index()]
    }

    /// The focus handle of the section's header. Return or Space on it folds or unfolds the section.
    pub(crate) fn header_focus(&self, section: Section) -> &FocusHandle {
        &self.headers[section.index()]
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
/// Height of the Resources tree's search above its rows, with the gap below it.
const RESOURCE_CHROME: f32 = CONTROL_HEIGHT + SPACE_2;
/// Height of the Mission tree's search and category filters above its rows, with the gaps.
const MISSION_CHROME: f32 = 2.0 * CONTROL_HEIGHT + 2.0 * SPACE_2;

/// One section as the outline lays it out.
struct Part<'a> {
    section: Section,
    /// Tracked on the section's root, so focus anywhere in it maps to its help page.
    focus: Option<&'a FocusHandle>,
    /// Drawn at the right of the header, after the title, in order.
    trailing: Vec<AnyElement>,
    /// Rows the body holds now.
    rows: usize,
    /// Height the body needs above its rows.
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

/// Rows held by each section: Resources, Mission, Output, Files.
fn section_rows(view: &MainWindow, cx: &App) -> [usize; Section::COUNT] {
    [
        view.resource_book.tree.read(cx).rendered_row_count(),
        view.mission_book.tree.read(cx).rendered_row_count(),
        view.output_tree().read(cx).rows().len(),
        view.workspace
            .listing
            .as_ref()
            .map_or(0, |listing| listing.files.len()),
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
    let open = state.is_open(part.section);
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
        chrome: RESOURCE_CHROME,
        adding: view.resource_book.tree.read(cx).is_adding(),
    }
}

/// The Mission sequence part. Its header holds the "+" that appends a command.
fn mission_part<'a>(view: &'a MainWindow, rows: usize, cx: &App) -> Part<'a> {
    Part {
        section: Section::Mission,
        focus: Some(&view.mission_book.section_focus),
        trailing: vec![mission_append_button(&view.mission_book.tree, cx).into_any_element()],
        rows,
        chrome: MISSION_CHROME,
        adding: view.mission_book.tree.read(cx).adding().is_some(),
    }
}

/// Renders the outline: the four sections in one column, which scrolls only when the open
/// sections do not fit even at their least height. `close` is the compact layout's close button,
/// drawn in the Resources header.
pub(crate) fn render_outline(
    view: &MainWindow,
    close: Option<AnyElement>,
    cx: &Context<MainWindow>,
) -> impl IntoElement {
    let rows = section_rows(view, cx);
    let state = &view.part_focus.outline;
    let resources = resources_part(view, close, rows[0], cx);
    let mission = mission_part(view, rows[1], cx);
    let output = Part {
        section: Section::Output,
        focus: Some(&view.part_focus.output),
        trailing: Vec::new(),
        rows: rows[2],
        chrome: 0.0,
        adding: false,
    };
    let files = Part {
        section: Section::Files,
        focus: None,
        trailing: vec![open_folder_button(view, cx).into_any_element()],
        rows: rows[3],
        chrome: CONTROL_HEIGHT,
        adding: false,
    };
    v_flex()
        .id("outline-scroll")
        .test_support()
        .size_full()
        .min_h_0()
        .overflow_y_scroll()
        .child(section_element(
            state,
            resources,
            || render_resources_body(view, cx).into_any_element(),
            cx,
        ))
        .child(section_element(
            state,
            mission,
            || render_mission_body(view, cx).into_any_element(),
            cx,
        ))
        .child(section_element(
            state,
            output,
            || render_output_body(view),
            cx,
        ))
        .child(section_element(
            state,
            files,
            || render_files_body(view, cx).into_any_element(),
            cx,
        ))
}
