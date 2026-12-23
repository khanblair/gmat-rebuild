//! Keyboard-operable permission mode selector in the agent chat box. Its last row, "Saved rules...",
//! runs a callback that opens the Permissions page of Settings.

use gpui_kit::{
    Anchor, Context, ElementId, EventEmitter, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Role, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    base::actions::Cancel,
    component::{
        ActiveTheme as _, Icon, Selectable as _, Sizable as _, Theme, button::Button, h_flex,
        popover::Popover, v_flex,
    },
    div, px,
};

use crate::{
    components::{
        agent_conversation_model::{ModeMenuEvent, PermissionMode},
        agent_panel_rows::CloseCallback,
    },
    tokens::{
        ICON_SMALL, RADIUS_CONTROL, RADIUS_OVERLAY, SPACE_1, SPACE_2, TYPE_DENSE_SIZE,
        TYPE_LABEL_SIZE,
    },
};

const MENU_WIDTH_PX: f32 = 280.0;

/// Dropdown menu allowing the user to pick `read-only`, `ask`, or `auto` permission mode.
pub struct ModeMenu {
    mode: PermissionMode,
    open: bool,
    active_index: usize,
    trigger_focus: FocusHandle,
    menu_focus: FocusHandle,
    on_saved_rules: Option<CloseCallback>,
}

impl EventEmitter<ModeMenuEvent> for ModeMenu {}

impl ModeMenu {
    pub fn new(mode: PermissionMode, cx: &mut Context<Self>) -> Self {
        Self {
            mode,
            open: false,
            active_index: mode.index(),
            trigger_focus: cx.focus_handle().tab_stop(true),
            menu_focus: cx.focus_handle().tab_stop(true),
            on_saved_rules: None,
        }
    }

    /// Sets what "Saved rules..." does.
    pub fn set_on_saved_rules(&mut self, callback: CloseCallback, cx: &mut Context<Self>) {
        self.on_saved_rules = Some(callback);
        cx.notify();
    }

    /// Closes the menu, gives focus back to the trigger, then runs the saved rules callback.
    fn open_saved_rules(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = false;
        self.trigger_focus.focus(window, cx);
        cx.notify();
        if let Some(callback) = self.on_saved_rules.clone() {
            callback(window, cx);
        }
    }

    pub fn mode(&self) -> PermissionMode {
        self.mode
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

    /// Sets the displayed mode without emitting [`ModeMenuEvent::Changed`].
    pub fn set_mode(&mut self, mode: PermissionMode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.active_index = mode.index();
        cx.notify();
    }

    fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = true;
        self.active_index = self.mode.index();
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

    fn select_mode(&mut self, mode: PermissionMode, window: &mut Window, cx: &mut Context<Self>) {
        let changed = self.mode != mode;
        self.mode = mode;
        self.active_index = mode.index();
        self.open = false;
        self.trigger_focus.focus(window, cx);
        if changed {
            cx.emit(ModeMenuEvent::Changed(mode));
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
        // The modes come first, then "Saved rules...".
        let count = PermissionMode::ALL.len() + 1;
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
                if self.active_index == PermissionMode::ALL.len() {
                    self.open_saved_rules(window, cx);
                } else {
                    let chosen = PermissionMode::ALL[self.active_index];
                    self.select_mode(chosen, window, cx);
                }
            }
            "escape" => {
                self.close_menu(true, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn render_trigger(&self) -> Button {
        let label = format!("Permission mode: {}", self.mode.label());

        Button::new("mode-menu-trigger")
            .xsmall()
            .outline()
            .icon(self.mode.icon())
            .label(self.mode.label())
            .accessibility_label(label)
            .selected(self.open)
            .track_focus(&self.trigger_focus)
            .tab_stop(true)
    }

    fn render_option_body(mode: PermissionMode, selected: bool, theme: &Theme) -> impl IntoElement {
        v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(SPACE_1))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(SPACE_2))
                    .child(
                        div()
                            .text_size(px(TYPE_DENSE_SIZE))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child(mode.label()),
                    )
                    .children(selected.then(|| {
                        div()
                            .text_size(px(TYPE_LABEL_SIZE))
                            .text_color(theme.primary)
                            .child("Active")
                    })),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(TYPE_LABEL_SIZE))
                    .text_color(theme.muted_foreground)
                    .child(mode.description()),
            )
    }

    fn render_option(
        &self,
        mode: PermissionMode,
        is_active: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.mode == mode;
        let bg = if is_active {
            theme.list_active
        } else {
            theme.popover
        };
        let border_color = if is_active { theme.ring } else { bg };
        let aria = if selected {
            format!("{}, selected. {}", mode.label(), mode.description())
        } else {
            format!("{}. {}", mode.label(), mode.description())
        };
        let indicator_icon = if selected {
            LucideIcon::CircleCheck
        } else {
            mode.icon()
        };
        let indicator_color = if selected {
            theme.primary
        } else {
            mode.color(theme)
        };

        h_flex()
            .id(ElementId::Name(
                format!("mode-menu-option-{}", mode.id_slug()).into(),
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
                this.select_mode(mode, window, cx);
            }))
            .child(
                div().pt(px(2.0)).flex_shrink_0().child(
                    Icon::new(indicator_icon)
                        .with_size(px(ICON_SMALL))
                        .text_color(indicator_color),
                ),
            )
            .child(Self::render_option_body(mode, selected, theme))
    }

    fn render_menu_content(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = v_flex()
            .id("mode-menu-popover")
            .test_support()
            .role(Role::Menu)
            .aria_label("Permission modes")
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
                    .child("Permission mode"),
            );

        for (ix, mode) in PermissionMode::ALL.iter().enumerate() {
            list = list.child(self.render_option(*mode, ix == self.active_index, theme, cx));
        }
        list.child(self.render_saved_rules_row(theme, cx))
    }

    /// The "Saved rules..." row under the modes. It opens the Permissions page of Settings.
    fn render_saved_rules_row(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let is_active = PermissionMode::ALL.len() == self.active_index;
        let bg = if is_active {
            theme.list_active
        } else {
            theme.popover
        };
        let border_color = if is_active { theme.ring } else { bg };

        h_flex()
            .id("mode-menu-saved-rules")
            .test_support()
            .role(Role::MenuItem)
            .aria_label("Saved rules, opens Permissions settings")
            .w_full()
            .min_w_0()
            .p(px(SPACE_2))
            .items_center()
            .gap(px(SPACE_2))
            .rounded(px(RADIUS_CONTROL))
            .border_2()
            .border_color(border_color)
            .bg(bg)
            .cursor_pointer()
            .hover(|style| style.bg(theme.list_hover))
            .on_click(cx.listener(|this, _, window, cx| {
                this.open_saved_rules(window, cx);
            }))
            .child(
                Icon::new(LucideIcon::Settings)
                    .with_size(px(ICON_SMALL))
                    .text_color(theme.muted_foreground),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(TYPE_DENSE_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child("Saved rules..."),
            )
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

impl Render for ModeMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on_open_entity = cx.entity().clone();
        let content_entity = cx.entity().clone();
        let trigger = self.render_trigger();

        let popover = Popover::new("mode-menu-host")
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
