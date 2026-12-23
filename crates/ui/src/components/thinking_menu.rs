//! Keyboard-operable thinking effort selector, shown in the agent panel header beside the
//! permission mode menu. It follows `ModeMenu`: same keys, same popover, same focus rules.

use gpui_kit::{
    Anchor, Context, ElementId, EventEmitter, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Role, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, Window,
    base::actions::Cancel,
    component::{
        ActiveTheme as _, Icon, Selectable as _, Sizable as _, Theme, button::Button, h_flex,
        popover::Popover, v_flex,
    },
    div, px,
};

use crate::{
    components::thinking_effort::ThinkingEffort,
    tokens::{
        ICON_SMALL, RADIUS_CONTROL, RADIUS_OVERLAY, SPACE_1, SPACE_2, TYPE_DENSE_SIZE,
        TYPE_LABEL_SIZE,
    },
};

const MENU_WIDTH_PX: f32 = 280.0;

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
            "down" => {
                self.active_index = (self.active_index + 1) % count;
                cx.notify();
            }
            "up" => {
                self.active_index = (self.active_index + count - 1) % count;
                cx.notify();
            }
            "home" => {
                self.active_index = 0;
                cx.notify();
            }
            "end" => {
                self.active_index = count - 1;
                cx.notify();
            }
            "enter" | "space" => {
                let chosen = ThinkingEffort::ALL[self.active_index];
                self.select_effort(chosen, window, cx);
            }
            "escape" => {
                self.close_menu(true, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn render_trigger(&self) -> Button {
        let label = match self.note {
            Some(note) => format!("Thinking effort: {}. {note}", self.effort.label()),
            None => format!("Thinking effort: {}", self.effort.label()),
        };
        Button::new("thinking-menu-trigger")
            .xsmall()
            .outline()
            .icon(self.effort.icon())
            .label(self.effort.label())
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
    ) -> impl IntoElement {
        let selected = self.effort == effort;
        let bg = if is_active {
            theme.list_active
        } else {
            theme.popover
        };
        let border_color = if is_active { theme.ring } else { bg };
        let aria = if selected {
            format!("{}, selected. {}", effort.label(), effort.description())
        } else {
            format!("{}. {}", effort.label(), effort.description())
        };
        h_flex()
            .id(ElementId::Name(
                format!("thinking-menu-option-{}", effort.id_slug()).into(),
            ))
            .test_support()
            .role(Role::MenuItem)
            .aria_label(aria)
            .w_full()
            .min_w_0()
            .p(px(SPACE_2))
            .items_start()
            .gap(px(SPACE_2))
            .rounded(px(RADIUS_CONTROL))
            .border_2()
            .border_color(border_color)
            .bg(bg)
            .cursor_pointer()
            .hover(|style| style.bg(theme.list_hover))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select_effort(effort, window, cx);
            }))
            .child(option_body(effort, selected, theme))
    }

    fn render_menu_content(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = v_flex()
            .id("thinking-menu-popover")
            .test_support()
            .role(Role::Menu)
            .aria_label("Thinking effort")
            .w(px(MENU_WIDTH_PX))
            .p(px(SPACE_2))
            .gap(px(SPACE_1))
            .rounded(px(RADIUS_OVERLAY))
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_md()
            .track_focus(&self.menu_focus)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                this.close_menu(true, window, cx);
                cx.stop_propagation();
            }))
            .on_key_down(cx.listener(Self::on_menu_key_down))
            .child(
                div()
                    .px(px(SPACE_2))
                    .py(px(SPACE_1))
                    .text_size(px(TYPE_LABEL_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.muted_foreground)
                    .child("Thinking effort"),
            );
        for (ix, effort) in ThinkingEffort::ALL.iter().enumerate() {
            list = list.child(self.render_option(*effort, ix == self.active_index, theme, cx));
        }
        list.children(self.note.map(|note| {
            div()
                .px(px(SPACE_2))
                .py(px(SPACE_1))
                .w_full()
                .min_w_0()
                .whitespace_normal()
                .text_size(px(TYPE_LABEL_SIZE))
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
        let trigger = self.render_trigger();
        let popover = Popover::new("thinking-menu-host")
            .anchor(Anchor::TopRight)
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

/// The icon and the label and description of one effort option.
fn option_body(effort: ThinkingEffort, selected: bool, theme: &Theme) -> impl IntoElement {
    h_flex()
        .w_full()
        .items_start()
        .gap(px(SPACE_2))
        .child(
            div().pt(px(2.0)).flex_shrink_0().child(
                Icon::new(if selected {
                    gpui_kit::assets::IconName::CircleCheck
                } else {
                    effort.icon()
                })
                .with_size(px(ICON_SMALL))
                .text_color(if selected {
                    theme.primary
                } else {
                    theme.muted_foreground
                }),
            ),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(SPACE_1))
                .child(
                    div()
                        .text_size(px(TYPE_DENSE_SIZE))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child(effort.label()),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .whitespace_normal()
                        .text_size(px(TYPE_LABEL_SIZE))
                        .text_color(theme.muted_foreground)
                        .child(effort.description()),
                ),
        )
}
