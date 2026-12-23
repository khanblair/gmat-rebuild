//! The work area's row of document tabs. One row draws one group of tabs: the whole window's
//! tabs below 1600 px, or one side of the split from 1600 px. Each tab shows its title and a
//! close control, except the mission's script, which stays open.

use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Styled as _, TestSupportExt as _,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        tab::{Tab, TabBar},
    },
    div, px,
};
use ui::{components::escape_visible_text, tokens::CONTROL_HEIGHT};

use crate::documents::{DocKind, DocTab, Group};
use crate::script_pane::ScriptPane;
use crate::shell::MainWindow;
use crate::shell_documents::MISSION_KEY;

/// Draws the tab row of one group. `id` names the row. `width_px` is the window width, which
/// decides whether the row shows only its own group's tabs.
pub(crate) fn render_tab_row(
    view: &MainWindow,
    id: &'static str,
    group: Group,
    width_px: f32,
    cx: &Context<MainWindow>,
) -> AnyElement {
    let docs = &view.documents;
    let indices = docs.tabs_in_group(group, width_px);
    let selected = docs
        .group_selected(group, width_px)
        .and_then(|shown| indices.iter().position(|&index| index == shown));
    let tabs: Vec<Tab> = indices
        .iter()
        .map(|&index| doc_tab(view, index, cx))
        .collect();
    let theme = cx.theme();
    let mut bar = TabBar::new(id)
        .underline()
        .h(px(CONTROL_HEIGHT))
        .bg(theme.tab_bar)
        .border_b_1()
        .border_color(theme.border)
        .children(tabs);
    if let Some(selected) = selected {
        bar = bar.selected_index(selected);
    }
    // The row's id is on a wrapper, so tests can measure the row's bounds.
    div()
        .id(id)
        .test_support()
        .w_full()
        .min_w_0()
        .child(bar)
        .into_any_element()
}

/// One tab for the document at `index`: its title, a click that focuses it, and a close control
/// unless it is the mission's script.
fn doc_tab(view: &MainWindow, index: usize, cx: &Context<MainWindow>) -> Tab {
    let doc = &view.documents.tabs()[index];
    let kind = doc.kind;
    let key = doc.key.clone();
    let label = escape_visible_text(&doc_title(view, doc, cx))
        .text
        .to_string();
    let click_key = key.clone();
    let mut tab = Tab::new()
        .label(label.clone())
        .aria_label(label.clone())
        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
            this.doc_clicked(kind, &click_key, event.click_count(), cx);
        }));
    if !is_mission(doc) {
        let close = Button::new(("doc-close", index))
            .ghost()
            .xsmall()
            .icon(LucideIcon::Close)
            .tooltip("Close tab")
            .accessibility_label(format!("Close {label}"))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                // The tab's own click must not also focus the tab being closed.
                cx.stop_propagation();
                this.close_doc(kind, &key, window, cx);
            }));
        tab = tab.suffix(close);
    }
    tab
}

/// The mission's script tab. It has no close control.
fn is_mission(doc: &DocTab) -> bool {
    doc.kind == DocKind::Script && doc.key == MISSION_KEY
}

/// The title a tab shows. A script tab shows its file's path, with a mark while it holds unsaved
/// text. Other tabs show the title they were opened with.
fn doc_title(view: &MainWindow, doc: &DocTab, cx: &App) -> String {
    if doc.kind == DocKind::Script
        && let Some(pane) = view.script_pane_for_key(&doc.key)
    {
        return script_tab_label(&pane, cx);
    }
    doc.title.clone()
}

/// The script tab's label: the file's path in the folder, with a mark while it holds unsaved text.
pub(crate) fn script_tab_label(pane: &Entity<ScriptPane>, cx: &App) -> String {
    let pane = pane.read(cx);
    let name = pane.open_path().unwrap_or("No mission");
    if pane.is_dirty(cx) {
        format!("{name} *")
    } else {
        name.to_owned()
    }
}
