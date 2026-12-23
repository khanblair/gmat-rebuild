//! The Files section of the left panel: the workspace folder's `.script`, `.gmf` and `.py` files.
//! Choosing a file opens it through `MainWindow::open_listed_file`.

use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div,
};
use ui::components::escape_visible_text;

use crate::shell::MainWindow;
use crate::workspace_files::is_python_name;

/// The "Open folder" button in the Files header. Its label, tooltip and disabled state follow
/// the same rules as the toolbar button it replaces.
pub(crate) fn open_folder_button(view: &MainWindow, cx: &Context<MainWindow>) -> Button {
    let blocked = view.run_actions_blocked();
    Button::new("files-open-folder")
        .small()
        .ghost()
        .icon(LucideIcon::FolderOpen)
        .label("Folder")
        .tooltip("Open a folder as the workspace")
        .accessibility_label("Open folder")
        .disabled(blocked)
        .on_click(cx.listener(|this, _, window, cx| this.open_folder_dialog(window, cx)))
}

/// One row for a listed file. Choosing the name opens it (a `.script` or `.gmf` file becomes the
/// mission; a `.py` file gets a tab). Edit opens a `.script` or `.gmf` file in a tab, and the
/// mission stays as it is.
fn file_row(rel: &str, ix: usize, cx: &Context<MainWindow>) -> impl IntoElement + use<> {
    let target = rel.to_owned();
    let edit_target = rel.to_owned();
    let label = escape_visible_text(rel).text;
    let name = div()
        .id(("workspace-file", ix))
        .flex_1()
        .min_w_0()
        .px_2()
        .py_1()
        .text_sm()
        .truncate()
        .cursor_pointer()
        .child(label)
        .on_click(cx.listener(move |this, _, window: &mut Window, cx| {
            this.open_listed_file(target.clone(), window, cx);
        }));
    let edit = (!is_python_name(rel)).then(|| {
        Button::new(("workspace-file-edit", ix))
            .small()
            .ghost()
            .label("Edit")
            .on_click(cx.listener(move |this, _, window: &mut Window, cx| {
                this.edit_listed_file(edit_target.clone(), window, cx);
            }))
            .into_any_element()
    });
    h_flex().w_full().min_w_0().child(name).children(edit)
}

/// Why the list is empty or short: no folder, a refused folder, a failed listing, a full list,
/// or a folder with no listed files.
fn status_lines(view: &MainWindow, cx: &Context<MainWindow>) -> Vec<gpui_kit::AnyElement> {
    let muted = cx.theme().muted_foreground;
    let danger = cx.theme().danger;
    let mut lines = Vec::new();
    let mut push = |text: String, color| {
        lines.push(
            div()
                .px_2()
                .py_1()
                .text_sm()
                .text_color(color)
                .child(text)
                .into_any_element(),
        );
    };
    if let Some(message) = view.workspace.error.clone() {
        push(message, danger);
    }
    match &view.workspace.listing {
        None if view.files_folder().is_none() => {
            push(
                "No folder is open. Open a mission or a folder.".to_owned(),
                muted,
            );
        }
        None => {}
        Some(listing) => {
            if listing.files.is_empty() {
                push("No .script, .gmf or .py files here.".to_owned(), muted);
            }
            if listing.truncated {
                push(
                    "The list is cut short. Open a smaller folder to see more.".to_owned(),
                    muted,
                );
            }
        }
    }
    lines
}

/// Whether a listed file path contains the sidebar search text, ignoring case. A blank search
/// matches every file.
fn file_matches(rel: &str, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    needle.is_empty() || rel.to_lowercase().contains(&needle)
}

/// How many listed files the sidebar search keeps.
pub(crate) fn matching_file_count(view: &MainWindow) -> usize {
    let query = view.part_focus.outline.query();
    view.workspace.listing.as_ref().map_or(0, |listing| {
        listing
            .files
            .iter()
            .filter(|rel| file_matches(rel, query))
            .count()
    })
}

/// Renders the Files section's body: the status lines and one row per listed file that the
/// sidebar search keeps. The outline draws the header and its Folder button.
pub(crate) fn render_files_body(
    view: &MainWindow,
    cx: &Context<MainWindow>,
) -> impl IntoElement + use<> {
    let query = view.part_focus.outline.query();
    let rows: Vec<gpui_kit::AnyElement> = view
        .workspace
        .listing
        .as_ref()
        .map(|listing| {
            listing
                .files
                .iter()
                .enumerate()
                .filter(|(_, rel)| file_matches(rel, query))
                .map(|(ix, rel)| file_row(rel, ix, cx).into_any_element())
                .collect()
        })
        .unwrap_or_default();
    let status = status_lines(view, cx);
    v_flex().size_full().min_h_0().children(status).child(
        div()
            .id("workspace-files-list")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(rows),
    )
}
