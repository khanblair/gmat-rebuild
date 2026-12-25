//! Virtualized agent conversation panel with its header, chat box and mode, model and effort
//! menus.

use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Render, Styled, Subscription, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Theme,
        input::{InputEvent, TextareaState},
        message_scroller::MessageScrollerState,
        v_flex,
    },
    div, px,
};

use crate::{
    components::{
        agent_conversation_model::{AgentTurnState, ModeMenuEvent, PermissionMode},
        agent_model::AgentPanelEvent,
        agent_panel_empty::MissionContext,
        agent_panel_header::{AgentHeaderProps, agent_close_tooltip, render_agent_header},
        agent_panel_question::{fill_question_cards, question_cards_in},
        agent_panel_rows::{AgentConversationRow, AgentEntryView, CloseCallback},
        composer::{EnterAction, enter_action},
        mode_menu::ModeMenu,
        model_menu::ModelMenu,
        question_card::QuestionCard,
        session_allowance_model::SessionAllowanceRow,
        thinking_effort::ThinkingEffort,
        thinking_menu::{ThinkingMenu, ThinkingMenuEvent},
    },
    tokens::{SPACE_3, SPACE_5, TYPE_DENSE_SIZE},
};

mod allowances;
mod body;
mod composer_view;
mod model_choice;
mod permissions;
mod state;
mod tokens;

use self::model_choice::{ModelChoice, new_model_menu};

/// Conversation view with a model menu and mode, effort and model controls in its chat box.
pub struct AgentPanel {
    mode_menu: Entity<ModeMenu>,
    thinking_menu: Entity<ThinkingMenu>,
    model_menu: Entity<ModelMenu>,
    model_choice: ModelChoice,
    turn_state: AgentTurnState,
    reported_tokens: u64,
    allowances: Vec<SessionAllowanceRow>,
    rules_problem: Option<String>,
    pub(super) rows: Vec<AgentConversationRow>,
    pub(super) entry_views: Vec<AgentEntryView>,
    pub(super) scroller_state: Entity<MessageScrollerState>,
    input_state: Entity<TextareaState>,
    panel_focus: FocusHandle,
    send_focus: FocusHandle,
    stop_focus: FocusHandle,
    rendered_indices: Rc<RefCell<BTreeSet<usize>>>,
    next_message_id: u64,
    overlay: bool,
    on_close: Option<CloseCallback>,
    on_open_settings: Option<CloseCallback>,
    mission: MissionContext,
    /// Tool call groups the user closed, by the id of their first call.
    collapsed_groups: BTreeSet<String>,
    /// (approval request id, tool call id).
    approval_calls: Vec<(String, String)>,
    /// The hint the text field shows now.
    placeholder_shown: String,
    _subs: Vec<Subscription>,
    pub(super) row_subs: Vec<Subscription>,
}

impl EventEmitter<AgentPanelEvent> for AgentPanel {}

impl AgentPanel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mode_menu = cx.new(|cx| ModeMenu::new(PermissionMode::default(), cx));
        let thinking_menu = cx.new(|cx| ThinkingMenu::new(ThinkingEffort::default(), cx));
        let scroller_state = cx.new(|cx| MessageScrollerState::new(0, cx));
        let input_state = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 8)
                .submit_on_enter(true)
        });

        let mode_sub = cx.subscribe(&mode_menu, |_, _, event, cx| {
            let ModeMenuEvent::Changed(mode) = *event;
            cx.emit(AgentPanelEvent::ModeChanged { mode });
        });
        let thinking_sub = cx.subscribe(&thinking_menu, |_, _, event, cx| {
            let ThinkingMenuEvent::Changed(effort) = *event;
            cx.emit(AgentPanelEvent::ThinkingEffortChanged { effort });
        });
        let input_sub = subscribe_input(&input_state, window, cx);

        Self {
            mode_menu,
            thinking_menu,
            model_menu: new_model_menu(cx),
            model_choice: ModelChoice::default(),
            turn_state: AgentTurnState::Idle,
            reported_tokens: 0,
            allowances: Vec::new(),
            rules_problem: None,
            rows: Vec::new(),
            entry_views: Vec::new(),
            scroller_state,
            input_state,
            panel_focus: cx.focus_handle().tab_stop(true),
            send_focus: cx.focus_handle().tab_stop(true),
            stop_focus: cx.focus_handle().tab_stop(true),
            rendered_indices: Rc::new(RefCell::new(BTreeSet::new())),
            next_message_id: 1,
            overlay: false,
            on_close: None,
            on_open_settings: None,
            mission: MissionContext::default(),
            collapsed_groups: BTreeSet::new(),
            approval_calls: Vec::new(),
            placeholder_shown: String::new(),
            _subs: vec![mode_sub, thinking_sub, input_sub],
            row_subs: Vec::new(),
        }
    }

    pub fn set_on_close(
        &mut self,
        handler: impl Fn(&mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.on_close = Some(Rc::new(handler));
        cx.notify();
    }

    /// Runs `handler` for "Provider settings" in the model menu.
    pub fn set_on_open_settings(
        &mut self,
        handler: impl Fn(&mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.on_open_settings = Some(Rc::new(handler));
        self.sync_model_menu(cx);
        cx.notify();
    }

    /// Moves keyboard focus to the chat box. The app uses it after the Settings screen closes.
    pub fn focus_composer(&self, window: &mut Window, cx: &mut App) {
        self.input_state
            .update(cx, |state, cx| state.focus(window, cx));
    }

    /// Runs `handler` for "Saved rules..." in the mode menu.
    pub fn set_on_saved_rules(
        &mut self,
        handler: impl Fn(&mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        let callback: CloseCallback = Rc::new(handler);
        self.mode_menu
            .update(cx, |menu, cx| menu.set_on_saved_rules(callback, cx));
    }

    pub fn is_overlay(&self) -> bool {
        self.overlay
    }

    pub fn set_overlay(&mut self, overlay: bool, cx: &mut Context<Self>) {
        if self.overlay != overlay {
            self.overlay = overlay;
            cx.notify();
        }
    }

    pub fn close_tooltip(&self) -> &'static str {
        agent_close_tooltip(self.overlay)
    }

    pub fn mode_menu(&self) -> &Entity<ModeMenu> {
        &self.mode_menu
    }

    pub fn mode(&self, cx: &App) -> PermissionMode {
        self.mode_menu.read(cx).mode()
    }

    pub fn thinking_menu(&self) -> &Entity<ThinkingMenu> {
        &self.thinking_menu
    }

    pub fn model_menu(&self) -> &Entity<ModelMenu> {
        &self.model_menu
    }

    /// Shows the saved thinking effort and the model's note in the menu, without emitting a change.
    pub fn set_thinking_effort(
        &mut self,
        effort: ThinkingEffort,
        note: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        self.thinking_menu
            .update(cx, |menu, cx| menu.set_state(effort, note, cx));
    }

    pub fn turn_state(&self) -> AgentTurnState {
        self.turn_state
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn entry_views(&self) -> &[AgentEntryView] {
        &self.entry_views
    }

    /// The question cards on screen, oldest first. A card exists after the first render.
    pub fn question_cards(&self) -> Vec<Entity<QuestionCard>> {
        question_cards_in(&self.rows)
    }

    pub fn panel_focus(&self) -> &FocusHandle {
        &self.panel_focus
    }

    pub fn send_focus(&self) -> &FocusHandle {
        &self.send_focus
    }

    pub fn stop_focus(&self) -> &FocusHandle {
        &self.stop_focus
    }

    pub fn input_state(&self) -> &Entity<TextareaState> {
        &self.input_state
    }

    pub fn scroller_state(&self) -> &Entity<MessageScrollerState> {
        &self.scroller_state
    }

    pub fn rendered_indices(&self) -> Vec<usize> {
        self.rendered_indices.borrow().iter().copied().collect()
    }

    pub fn is_following_tail(&self, cx: &App) -> bool {
        self.scroller_state.read(cx).is_following_tail()
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let panel = cx.entity().downgrade();
        let on_new_chat: CloseCallback = Rc::new(move |_, cx| {
            let _ = panel.update(cx, |_, cx| cx.emit(AgentPanelEvent::NewChat));
        });
        render_agent_header(
            AgentHeaderProps {
                overlay: self.overlay,
                on_close: self.on_close.clone(),
                turn: self.turn_state,
                on_new_chat,
            },
            cx,
        )
    }
}

/// Return sends the text, and Shift+Return adds a line in the chat box.
fn subscribe_input(
    input_state: &Entity<TextareaState>,
    window: &mut Window,
    cx: &mut Context<AgentPanel>,
) -> Subscription {
    cx.subscribe_in(
        input_state,
        window,
        |this, _, event, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { shift, .. } if enter_action(*shift) == EnterAction::Send => {
                this.submit_input(window, cx);
            }
            _ => {}
        },
    )
}

/// The warning that the saved rules file is broken.
fn danger_line(text: String, theme: &Theme) -> impl IntoElement {
    div()
        .px(px(SPACE_5))
        .py(px(SPACE_3))
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.danger)
        .child(text)
}

impl Render for AgentPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        fill_question_cards(&mut self.rows, &mut self.row_subs, window, cx);
        self.sync_placeholder(window, cx);
        self.rendered_indices.borrow_mut().clear();
        let theme = cx.theme().clone();
        let header = self.render_header(cx);
        let body = self.render_body(cx);
        let allowances = self.render_allowances(&theme, cx);
        let rules_problem = self.rules_problem.clone().map(|m| danger_line(m, &theme));
        let banner = self.render_banner(&theme, cx);
        let composer = self.render_composer(&theme, cx);

        v_flex()
            .id("agent-panel")
            .test_support()
            .size_full()
            .min_w_0()
            .track_focus(&self.panel_focus)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .child(body),
            )
            .children(allowances)
            .children(rules_problem)
            .children(banner)
            .child(composer)
    }
}
