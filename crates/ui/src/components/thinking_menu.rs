//! Keyboard-operable thinking effort selector, shown in the agent chat box beside the model
//! menu. It follows `ModeMenu`: same keys, same popover, same focus rules.

use gpui_kit::{
    Anchor, Context, ElementId, EventEmitter, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Role, StatefulInteractiveElement as _, Styled,
    TestSupportExt as _, Window,
    base::actions::Cancel,
    component::{ActiveTheme as _, Selectable as _, Theme, button::Button, popover::Popover},
    div, px,
};

use crate::{
    components::{
        menu_parts::{check_mark, chip, menu_box, menu_row},
        thinking_effort::ThinkingEffort,
    },
    tokens::{SPACE_2, SPACE_3, TYPE_BODY_SIZE, TYPE_DENSE_SIZE},
};

const MENU_WIDTH_PX: f32 = 190.0;

/// Emitted when the user picks a different thinking effort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThinkingMenuEvent {
    Changed(ThinkingEffort),
}

/// Dropdown that picks `Default`, `Low`, `Medium` or `High` thinking effort.
pub struct ThinkingMenu {
    effort: ThinkingEffort,
    /// Why the selected model takes no effort, shown in the menu. `None` when it does.
    note: Option<&'static str>,
    open: bool,
    active_index: usize,
    trigger_focus: FocusHandle,
    menu_focus: FocusHandle,
}

impl EventEmitter<ThinkingMenuEvent> for ThinkingMenu {}

impl ThinkingMenu {
    pub fn new(effort: ThinkingEffort, cx: &mut Context<Self>) -> Self {
        Self {
            effort,
            note: None,
            open: false,
            active_index: effort.index(),
            trigger_focus: cx.focus_handle().tab_stop(true),
            menu_focus: cx.focus_handle().tab_stop(true),
        }
    }

    pub fn effort(&self) -> ThinkingEffort {
        self.effort
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn active_index(&self) -> usize {
        self.active_index
    }

    pub fn trigger_focus(&self) -> &FocusHandle {
        &self.trigger_focus
    }

    pub fn menu_focus(&self) -> &FocusHandle {
        &self.menu_focus
    }

    /// Shows a saved effort and the model's note, without emitting [`ThinkingMenuEvent::Changed`].
    pub fn set_state(
        &mut self,
        effort: ThinkingEffort,
        note: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        self.effort = effort;
        self.note = note;
        self.active_index = effort.index();
        cx.notify();
    }

    fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = true;
        self.active_index = self.effort.index();
        self.menu_focus.focus(window, cx);
        cx.notify();
    }

    fn close_menu(&mut self, restore_focus: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        self.open = false;
        if restore_focus {
            self.trigger_focus.focus(window, cx);
        }
        cx.notify();
    }

    fn select_effort(
        &mut self,
        effort: ThinkingEffort,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let changed = self.effort != effort;
        self.effort = effort;
        self.active_index = effort.index();
        self.open = false;
        self.trigger_focus.focus(window, cx);
        if changed {
            cx.emit(ThinkingMenuEvent::Changed(effort));
        }
        cx.notify();
    }

    fn on_trigger_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event.keystroke.key.as_str() {
            "enter" | "space" | "down" | "up" => {
                if self.open {
                    self.close_menu(true, window, cx);
                } else {
                    self.open_menu(window, cx);
                }
                cx.stop_propagation();
            }
            "escape" if self.open => {
                self.close_menu(true, window, cx);
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    fn on_menu_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = ThinkingEffort::ALL.len();
        match event.keystroke.key.as_str() {
            "down" => self.active_index = (self.active_index + 1) % count,
            "up" => self.active_index = (self.active_index + count - 1) % count,
            "home" => self.active_index = 0,
            "end" => self.active_index = count - 1,
            "enter" | "space" => {
                let chosen = ThinkingEffort::ALL[self.active_index];
                self.select_effort(chosen, window, cx);
            }
            "escape" => self.close_menu(true, window, cx),
            _ => return,
        }
        cx.notify();
        cx.stop_propagation();
    }

    fn render_trigger(&self, theme: &Theme) -> Button {
        let label = match self.note {
            Some(note) => format!("Thinking effort: {}. {note}", self.effort.label()),
            None => format!("Thinking effort: {}", self.effort.label()),
        };
        chip(
            "thinking-menu-trigger",
            None,
            self.effort.label().to_owned(),
            false,
            theme,
        )
        .accessibility_label(label)
        .selected(self.open)
        .track_focus(&self.trigger_focus)
        .tab_stop(true)
    }

    fn render_option(
        &self,
        effort: ThinkingEffort,
        is_active: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let selected = self.effort == effort;
        let aria = if selected {
            format!("{}, selected. {}", effort.label(), effort.description())
        } else {
            format!("{}. {}", effort.label(), effort.description())
        };
        let id = ElementId::Name(format!("thinking-menu-option-{}", effort.id_slug()).into());
        menu_row(id, is_active, theme)
            .test_support()
            .role(Role::MenuItem)
            .aria_label(aria)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select_effort(effort, window, cx);
            }))
            .child(check_mark(selected, theme))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(TYPE_BODY_SIZE))
                    .text_color(theme.foreground)
                    .child(effort.label()),
            )
    }

    fn render_menu_content(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = menu_box("thinking-menu-popover", MENU_WIDTH_PX, theme)
            .test_support()
            .role(Role::Menu)
            .aria_label("Thinking effort")
            .track_focus(&self.menu_focus)
            .tab_stop(true)
            .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                this.close_menu(true, window, cx);
                cx.stop_propagation();
            }))
            .on_key_down(cx.listener(Self::on_menu_key_down));
        for (ix, effort) in ThinkingEffort::ALL.iter().enumerate() {
            list = list.child(self.render_option(*effort, ix == self.active_index, theme, cx));
        }
        list.children(self.note.map(|note| {
            div()
                .px(px(SPACE_3))
                .py(px(SPACE_2))
                .w_full()
                .min_w_0()
                .whitespace_normal()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.muted_foreground)
                .child(note)
        }))
    }

    fn handle_open_change(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if open {
            self.open_menu(window, cx);
        } else {
            self.close_menu(false, window, cx);
        }
    }

    fn render_popover_body(&mut self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        self.render_menu_content(&theme, cx).into_any_element()
    }
}

impl Render for ThinkingMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on_open_entity = cx.entity().clone();
        let content_entity = cx.entity().clone();
        let theme = cx.theme().clone();
        let trigger = self.render_trigger(&theme);
        // The chat box sits at the foot of the panel, so the menu opens upward.
        let popover = Popover::new("thinking-menu-host")
            .anchor(Anchor::BottomRight)
            .appearance(false)
            .track_focus(&self.menu_focus)
            .open(self.open)
            .on_open_change(move |open, window, cx| {
                on_open_entity.update(cx, |this, cx| this.handle_open_change(*open, window, cx));
            })
            .trigger(trigger)
            .content(move |_, _, cx| content_entity.update(cx, Self::render_popover_body));
        div()
            .on_key_down(cx.listener(Self::on_trigger_key_down))
            .child(popover)
    }
}
