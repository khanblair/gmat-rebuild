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
/// Height of a tree's search, filters and toolbar above its rows, with the gaps between them.
const TREE_CHROME: f32 = 3.0 * CONTROL_HEIGHT + 3.0 * SPACE_2;

/// One section as the outline lays it out.
struct Part<'a> {
    section: Section,
    /// Tracked on the section's root, so focus anywhere in it maps to its help page.
    focus: Option<&'a FocusHandle>,
    /// Drawn at the right of the header, after the title.
    trailing: Option<AnyElement>,
    /// Rows the body holds now.
    rows: usize,
    /// Height the body needs above its rows.
    chrome: f32,
}

/// The height a section asks for and the least it may shrink to, in px.
fn section_bounds(rows: usize, chrome: f32) -> (f32, f32) {
    let min = HEADER + chrome + MIN_ROWS as f32 * ROW_HEIGHT;
    let basis = HEADER + chrome + rows.max(MIN_ROWS) as f32 * ROW_HEIGHT;
    (basis, min)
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
    trailing: Option<AnyElement>,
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
    let (basis, min) = section_bounds(part.rows, part.chrome);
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
    let resources = Part {
        section: Section::Resources,
        focus: Some(&view.resource_book.section_focus),
        trailing: close,
        rows: rows[0],
        chrome: TREE_CHROME,
    };
    let mission = Part {
        section: Section::Mission,
        focus: Some(&view.mission_book.section_focus),
        trailing: None,
        rows: rows[1],
        chrome: TREE_CHROME,
    };
    let output = Part {
        section: Section::Output,
        focus: Some(&view.part_focus.output),
        trailing: None,
        rows: rows[2],
        chrome: 0.0,
    };
    let files = Part {
        section: Section::Files,
        focus: None,
        trailing: Some(open_folder_button(view, cx).into_any_element()),
        rows: rows[3],
        chrome: CONTROL_HEIGHT,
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
