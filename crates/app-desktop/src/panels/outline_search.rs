//! The sidebar's one search box, and what its keys and text do: Escape clears, Down moves into the
//! first section with a row to show, and the text filters the trees and the file list.

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement, Styled,
    TestSupportExt as _, Window,
    component::{ActiveTheme as _, input::Input},
    div, px,
};
use ui::icons::Glyph;

use crate::actions::CloseOverlay;
use crate::panels::outline::{OutlineState, Section, section_rows};
use crate::shell::MainWindow;

impl MainWindow {
    /// Sets the sidebar search text and filters the Resources, Mission and Output trees. The Files
    /// list reads the text when it draws.
    pub(crate) fn set_outline_query(&mut self, text: String, cx: &mut Context<Self>) {
        self.part_focus.outline.query = text.clone();
        self.resource_book
            .tree
            .update(cx, |tree, cx| tree.set_query(&text, cx));
        self.mission_book
            .tree
            .update(cx, |tree, cx| tree.set_query(&text, cx));
        let output = self.output_tree().clone();
        output.update(cx, |tree, cx| tree.set_query(&text, cx));
        cx.notify();
    }

    /// Clears the search box and the search it set.
    fn clear_outline_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let search = self.part_focus.outline.search.clone();
        search.update(cx, |state, cx| state.set_value("", window, cx));
        self.set_outline_query(String::new(), cx);
    }

    /// Keys in the search box. Down moves into the first open section that has a row to show. Escape
    /// is an action, see `search_box`.
    fn outline_search_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "down" {
            self.focus_first_match(window, cx);
            cx.stop_propagation();
        }
    }

    /// Moves the keyboard into the first open section with a row to show. Files has no list
    /// focus of its own, so its header takes the focus.
    fn focus_first_match(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows = section_rows(self, cx);
        let outline = &self.part_focus.outline;
        let targets = [
            (
                Section::Resources,
                self.resource_book.tree.read(cx).focus_handle().clone(),
            ),
            (
                Section::Mission,
                self.mission_book.tree.read(cx).focus_handle().clone(),
            ),
            (
                Section::Output,
                self.output_tree().read(cx).focus_handle().clone(),
            ),
            (Section::Files, outline.header_focus(Section::Files).clone()),
        ];
        for (section, handle) in targets {
            let count = rows[section.index()];
            if count > 0 && outline.shows_body(section, count) {
                handle.focus(window, cx);
                return;
            }
        }
    }
}

/// The search box above the sections. Escape and Down are read here; see `outline_search_key`.
pub(crate) fn search_box(state: &OutlineState, cx: &Context<MainWindow>) -> AnyElement {
    div()
        .id("outline-search")
        .test_support()
        .flex_none()
        .px(px(10.0))
        .pt(px(10.0))
        .pb(px(4.0))
        .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            this.outline_search_key(event, window, cx);
        }))
        // The window binds Escape to CloseOverlay. This handler sits below the window, so it runs
        // first: with a search set, Escape clears it and the overlay stays. Without one it passes on.
        .on_action(cx.listener(|this, _: &CloseOverlay, window, cx| {
            if !this.part_focus.outline.query().is_empty() {
                this.clear_outline_query(window, cx);
                cx.stop_propagation();
            }
        }))
        .child(
            // `Input::h` only sizes a multi-line input, so the height goes through the style.
            Styled::h(Input::new(&state.search), px(30.0))
                .bg(cx.theme().background)
                .text_size(px(12.0))
                .prefix(
                    Glyph::Search
                        .icon(14.0)
                        .text_color(cx.theme().muted_foreground),
                )
                .aria_label("Search resources, commands, outputs and files by name"),
        )
        .into_any_element()
}
