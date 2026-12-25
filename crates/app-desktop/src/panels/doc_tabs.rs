//! The work area's row of document tabs. One row draws one group of tabs: the whole window's
//! tabs below 1600 px, or one side of the split from 1600 px. Each tab shows an icon, its title,
//! a mark while it holds unsaved text and a close control.

use std::cell::RefCell;
use std::collections::HashMap;

use engine_protocol::PlotKind;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, ScrollHandle, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _,
    component::{
        ActiveTheme as _, Sizable as _, Size,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ui::{
    components::{escape_visible_text, resource_group_glyph},
    icons::Glyph,
    kit::{dot, text_button},
    tokens::{RADIUS_CARD, RADIUS_CONTROL, TAB_HEIGHT, TAB_STRIP_HEIGHT},
};

use crate::documents::{DocKind, DocTab, Group};
use crate::script_pane::ScriptPane;
use crate::shell::MainWindow;
use crate::shell_documents::PLOT_KEY;

/// The scroll position of each tab row, so a tab that gets the focus is brought into view.
#[derive(Default)]
pub(crate) struct TabScrolls(RefCell<HashMap<&'static str, TabScroll>>);

#[derive(Default)]
struct TabScroll {
    handle: ScrollHandle,
    /// The selected place and the tab count last drawn.
    shown: Option<(usize, usize)>,
}

impl TabScrolls {
    /// The handle of one row. It scrolls to the selected tab once each time that tab or the
    /// number of tabs changes, so the owner can still scroll the row by hand.
    fn follow(&self, id: &'static str, selected: Option<usize>, count: usize) -> ScrollHandle {
        let mut rows = self.0.borrow_mut();
        let row = rows.entry(id).or_default();
        let shown = selected.map(|place| (place, count));
        if row.shown != shown {
            row.shown = shown;
            if let Some(place) = selected {
                row.handle.scroll_to_item(place);
            }
        }
        row.handle.clone()
    }
}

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
    let selected = docs.group_selected(group, width_px);
    let place = indices.iter().position(|&index| selected == Some(index));
    let scroll = view
        .panel_state
        .tab_scrolls
        .follow(id, place, indices.len());
    let tabs: Vec<AnyElement> = indices
        .iter()
        .map(|&index| doc_tab(view, index, selected == Some(index), cx))
        .collect();
    let theme = cx.theme();
    div()
        .id(id)
        .test_support()
        .flex_none()
        .w_full()
        .min_w_0()
        .h(px(TAB_STRIP_HEIGHT))
        .rounded_tl(px(RADIUS_CARD - 1.0))
        .rounded_tr(px(RADIUS_CARD - 1.0))
        .bg(theme.tab_bar)
        .border_b_1()
        .border_color(theme.border)
        .flex()
        .child(
            h_flex()
                .id((id, 1_usize))
                .flex_1()
                .min_w_0()
                .h_full()
                .items_end()
                .gap(px(2.0))
                .px(px(8.0))
                .overflow_x_scroll()
                .track_scroll(&scroll)
                .children(tabs),
        )
        .children(side_by_side(view, selected, cx))
        .into_any_element()
}

/// The control that shows every plot side by side, at the end of the row that shows one
/// plot's tab while there is more than one plot.
fn side_by_side(
    view: &MainWindow,
    selected: Option<usize>,
    cx: &Context<MainWindow>,
) -> Option<AnyElement> {
    let doc = view.documents.tabs().get(selected?)?;
    if doc.kind != DocKind::Plot || doc.key == PLOT_KEY {
        return None;
    }
    let plots = view.plot_workspace().read(cx);
    let shown = plots.past().map_or(plots, |past| past.read(cx));
    if shown.plot_names().len() < 2 {
        return None;
    }
    let button = text_button("plots-side-by-side", "Side by side".into(), 12.0, 22.0)
        .ghost()
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.documents.open(DocKind::Plot, PLOT_KEY, "Plot");
            cx.notify();
        }));
    // Level with the titles of the tabs, which sit at the bottom of the row.
    let cell = h_flex()
        .flex_none()
        .h_full()
        .items_end()
        .px(px(8.0))
        .pb(px(4.0))
        .child(button);
    Some(cell.into_any_element())
}

/// The icon of a plot tab: its kind, or what the mission creates under that name.
fn plot_glyph(view: &MainWindow, key: &str, cx: &App) -> Glyph {
    let plots = view.plot_workspace().read(cx);
    let kind = plots
        .past()
        .and_then(|past| past.read(cx).kind_of(key))
        .or_else(|| plots.kind_of(key));
    let type_name = || {
        let tree = view.resource_book.tree.read(cx);
        let item = tree.resources().iter().find(|item| item.name == key)?;
        Some(item.type_name.clone())
    };
    match (kind, type_name().as_deref()) {
        (Some(PlotKind::Xy), _) | (None, Some("XYPlot")) => Glyph::Plot,
        (Some(PlotKind::GroundTrack), _) | (None, Some("GroundTrackPlot")) => Glyph::Map,
        (Some(PlotKind::DataDisplay), _) | (None, Some("DynamicDataDisplay")) => Glyph::List,
        _ => Glyph::Orbit,
    }
}

/// The icon of a tab: the file, the resource's group, the summary list, the view or the report.
fn tab_glyph(view: &MainWindow, doc: &DocTab, cx: &App) -> Glyph {
    let group = |name: &str| {
        let tree = view.resource_book.tree.read(cx);
        tree.resources()
            .iter()
            .find(|item| item.name == name)
            .map(|item| item.group)
    };
    match doc.kind {
        DocKind::Script | DocKind::Report => Glyph::File,
        DocKind::Record => Glyph::Record,
        DocKind::Resource => group(&doc.key).map_or(Glyph::Sat, resource_group_glyph),
        DocKind::Command => Glyph::List,
        DocKind::Plot => plot_glyph(view, &doc.key, cx),
    }
}

/// The button that focuses a tab: its icon, title and unsaved mark.
fn tab_button(view: &MainWindow, index: usize, active: bool, cx: &Context<MainWindow>) -> Button {
    let doc = &view.documents.tabs()[index];
    let kind = doc.kind;
    let key = doc.key.clone();
    let label = escape_visible_text(&doc_title(view, doc, cx))
        .text
        .to_string();
    let dirty = label.ends_with(" *") || has_unapplied(view, doc, cx);
    let shown = label.strip_suffix(" *").unwrap_or(&label).to_owned();
    let theme = cx.theme();
    let color = if active {
        theme.foreground
    } else {
        theme.muted_foreground
    };
    Button::new(("doc-tab", index))
        .ghost()
        .with_size(Size::Large)
        .h(px(TAB_HEIGHT - 2.0))
        .pl(px(10.0))
        .pr(px(4.0))
        .accessibility_label(label)
        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
            this.doc_clicked(kind, &key, event.click_count(), cx);
        }))
        .child(
            h_flex()
                .gap(px(6.0))
                .items_center()
                .text_size(px(12.0))
                .text_color(color)
                .whitespace_nowrap()
                .child(tab_glyph(view, doc, cx).icon(14.0))
                .child(shown)
                .children(dirty.then(|| dot(theme.muted_foreground, 7.0))),
        )
}

/// The close control of a tab.
fn close_button(view: &MainWindow, index: usize, cx: &Context<MainWindow>) -> Button {
    let doc = &view.documents.tabs()[index];
    let kind = doc.kind;
    let key = doc.key.clone();
    let title = escape_visible_text(&doc_title(view, doc, cx)).text;
    Button::new(("doc-close", index))
        .ghost()
        .with_size(Size::Large)
        .size(px(20.0))
        .px(px(0.0))
        .rounded(px(4.0))
        .mr(px(4.0))
        .tooltip("Close tab")
        .accessibility_label(format!("Close {title}"))
        .child(Glyph::Close.icon(10.0))
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.close_doc(kind, &key, window, cx);
        }))
}

/// One tab for the document at `index`. The active one joins the content under the row, with
/// an accent line on top.
fn doc_tab(view: &MainWindow, index: usize, active: bool, cx: &Context<MainWindow>) -> AnyElement {
    let theme = cx.theme();
    let height = if active { TAB_HEIGHT + 1.0 } else { TAB_HEIGHT };
    h_flex()
        .relative()
        .flex_none()
        .h(px(height))
        .items_center()
        .rounded_tl(px(RADIUS_CONTROL))
        .rounded_tr(px(RADIUS_CONTROL))
        .border_t_1()
        .border_l_1()
        .border_r_1()
        .border_color(gpui_kit::transparent_black())
        .when(active, |tab| {
            tab.mb(px(-1.0))
                .bg(theme.background)
                .border_color(theme.border)
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(2.0))
                        .bg(theme.primary),
                )
        })
        .child(tab_button(view, index, active, cx))
        .child(close_button(view, index, cx))
        .into_any_element()
}

/// A resource tab whose form holds a change that is not applied yet.
fn has_unapplied(view: &MainWindow, doc: &DocTab, cx: &App) -> bool {
    if doc.kind != DocKind::Resource {
        return false;
    }
    let form = view.resource_book.panel.read(cx).form();
    form.resource() == doc.key && form.modified_count() > 0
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
