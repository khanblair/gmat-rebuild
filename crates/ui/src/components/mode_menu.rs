//! Keyboard-operable permission mode selector in the agent chat box. Its last row, "Saved rules...",
//! runs a callback that opens the Permissions page of Settings.

use gpui_kit::{
    Anchor, Context, ElementId, EventEmitter, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Role, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, Window,
    base::actions::Cancel,
    component::{
        ActiveTheme as _, Selectable as _, Theme, button::Button, popover::Popover, v_flex,
    },
    div, px,
};

use crate::{
    components::{
        agent_conversation_model::{ModeMenuEvent, PermissionMode},
        agent_panel_rows::CloseCallback,
        menu_parts::{check_mark, chip, menu_box, menu_row},
    },
    icons::Glyph,
    tokens::{SPACE_1, SPACE_2, TYPE_BODY_SIZE, TYPE_DENSE_LINE, TYPE_DENSE_SIZE},
};

const MENU_WIDTH_PX: f32 = 292.0;

/// The modes in the order the menu lists them, from the most careful to the least.
const MENU_ORDER: [PermissionMode; 5] = [
    PermissionMode::Plan,
    PermissionMode::ReadOnly,
    PermissionMode::Ask,
    PermissionMode::Auto,
    PermissionMode::Bypass,
];

/// Where `mode` sits in the menu.
fn menu_index(mode: PermissionMode) -> usize {
    MENU_ORDER
        .iter()
        .position(|item| *item == mode)
        .unwrap_or(0)
}

fn mode_glyph(mode: PermissionMode) -> Glyph {
    match mode {
        PermissionMode::Plan => Glyph::List,
        PermissionMode::ReadOnly => Glyph::Eye,
        PermissionMode::Ask => Glyph::Shield,
        PermissionMode::Auto => Glyph::Bolt,
        PermissionMode::Bypass => Glyph::Warn,
    }
}

/// Dropdown menu allowing the user to pick the permission mode.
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
            active_index: menu_index(mode),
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
        self.active_index = menu_index(mode);
        cx.notify();
    }

    fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = true;
        self.active_index = menu_index(self.mode);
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
        self.active_index = menu_index(mode);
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
        let count = MENU_ORDER.len() + 1;
        match event.keystroke.key.as_str() {
            "down" => self.active_index = (self.active_index + 1) % count,
            "up" => self.active_index = (self.active_index + count - 1) % count,
            "home" => self.active_index = 0,
            "end" => self.active_index = count - 1,
            "enter" | "space" => match MENU_ORDER.get(self.active_index) {
                Some(chosen) => self.select_mode(*chosen, window, cx),
                None => self.open_saved_rules(window, cx),
            },
            "escape" => self.close_menu(true, window, cx),
            _ => return,
        }
        cx.notify();
        cx.stop_propagation();
    }

    fn render_trigger(&self, theme: &Theme) -> Button {
        let label = format!("Permission mode: {}", self.mode.label());
        chip(
            "mode-menu-trigger",
            Some(mode_glyph(self.mode)),
            self.mode.label().to_owned(),
            self.mode == PermissionMode::Bypass,
            theme,
        )
        .accessibility_label(label)
        .selected(self.open)
        .track_focus(&self.trigger_focus)
        .tab_stop(true)
    }

    fn render_option(
        &self,
        ix: usize,
        mode: PermissionMode,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let selected = self.mode == mode;
        let aria = if selected {
            format!("{}, selected. {}", mode.label(), mode.description())
        } else {
            format!("{}. {}", mode.label(), mode.description())
        };
        let name = if mode == PermissionMode::Bypass {
            theme.danger
        } else {
            theme.foreground
        };
        let id = ElementId::Name(format!("mode-menu-option-{}", mode.id_slug()).into());

        menu_row(id, ix == self.active_index, theme)
            .test_support()
            .role(Role::MenuItem)
            .aria_label(aria)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select_mode(mode, window, cx);
            }))
            .child(check_mark(selected, theme))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(TYPE_BODY_SIZE))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(name)
                            .child(mode.label()),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .whitespace_normal()
                            .text_size(px(TYPE_DENSE_SIZE))
                            .line_height(px(TYPE_DENSE_LINE))
                            .text_color(theme.muted_foreground)
                            .child(mode.description()),
                    ),
            )
    }

    /// The "Saved rules..." row under the modes. It opens the Permissions page of Settings.
    fn render_saved_rules_row(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_active = MENU_ORDER.len() == self.active_index;
        let row = menu_row("mode-menu-saved-rules", is_active, theme)
            .test_support()
            .role(Role::MenuItem)
            .aria_label("Saved rules, opens Permissions settings")
            .on_click(cx.listener(|this, _, window, cx| {
                this.open_saved_rules(window, cx);
            }))
            .child(check_mark(false, theme))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(TYPE_BODY_SIZE))
                    .text_color(theme.foreground)
                    .child("Saved rules..."),
            );
        div()
            .w_full()
            .mt(px(SPACE_1))
            .pt(px(SPACE_2))
            .border_t_1()
            .border_color(theme.border)
            .child(row)
    }

    fn render_menu_content(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = menu_box("mode-menu-popover", MENU_WIDTH_PX, theme)
            .test_support()
            .role(Role::Menu)
            .aria_label("Permission modes")
            .track_focus(&self.menu_focus)
            .tab_stop(true)
            .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                this.close_menu(true, window, cx);
                cx.stop_propagation();
            }))
            .on_key_down(cx.listener(Self::on_menu_key_down));
        for (ix, mode) in MENU_ORDER.iter().enumerate() {
            list = list.child(self.render_option(ix, *mode, theme, cx));
        }
        list.child(self.render_saved_rules_row(theme, cx))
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
        let theme = cx.theme().clone();
        let trigger = self.render_trigger(&theme);

        // The chat box sits at the foot of the panel, so the menu opens upward.
        let popover = Popover::new("mode-menu-host")
            .anchor(Anchor::BottomLeft)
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
