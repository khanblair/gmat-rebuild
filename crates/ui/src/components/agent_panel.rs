//! Virtualized agent conversation panel with state indicator, `ModeMenu`, and composer.

use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Render, Role, StatefulInteractiveElement as _, Styled,
    Subscription, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, Theme,
        button::{Button, ButtonVariants as _},
        input::{InputEvent, Textarea, TextareaState},
        message_scroller::{MessageScroller, MessageScrollerState},
        v_flex,
    },
    div, px,
};

use crate::{
    components::{
        agent_conversation_model::{
            AgentConversationState, AgentTurnState, ConversationItem, ModeMenuEvent, PermissionMode,
        },
        agent_model::{
            AgentEntry, AgentPanelEvent, AgentPanelState, ApprovalCardEvent, ToolCallRowEvent,
        },
        agent_panel_question::{fill_question_cards, question_cards_in},
        agent_panel_rows::{
            AgentConversationRow, AgentEntryView, AgentHeaderProps, CloseCallback,
            agent_close_tooltip, escape_and_wrap, prepare_agent_text, prepare_end_line,
            prepare_user_message, render_agent_header, render_composer_frame,
            render_conversation_row, render_empty_state, render_turn_state_bar,
        },
        approval_card::ApprovalCard,
        mode_menu::ModeMenu,
        question_card::QuestionCard,
        tool_call_row::ToolCallRow,
    },
    tokens::TYPE_DENSE_SIZE,
};

/// Conversation view with virtualized tail-following list, header `ModeMenu`, and composer.
pub struct AgentPanel {
    mode_menu: Entity<ModeMenu>,
    turn_state: AgentTurnState,
    rows: Vec<AgentConversationRow>,
    entry_views: Vec<AgentEntryView>,
    scroller_state: Entity<MessageScrollerState>,
    input_state: Entity<TextareaState>,
    panel_focus: FocusHandle,
    send_focus: FocusHandle,
    stop_focus: FocusHandle,
    settings_focus: FocusHandle,
    rendered_indices: Rc<RefCell<BTreeSet<usize>>>,
    next_message_id: u64,
    overlay: bool,
    on_close: Option<CloseCallback>,
    on_open_settings: Option<CloseCallback>,
    _subs: Vec<Subscription>,
    row_subs: Vec<Subscription>,
}

impl EventEmitter<AgentPanelEvent> for AgentPanel {}

impl AgentPanel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mode_menu = cx.new(|cx| ModeMenu::new(PermissionMode::default(), cx));
        let scroller_state = cx.new(|cx| MessageScrollerState::new(0, cx));
        let input_state = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 4)
                .submit_on_enter(true)
                .placeholder("Ask the agent about your mission...")
        });

        let mode_sub = cx.subscribe(&mode_menu, |_, _, event, cx| {
            let ModeMenuEvent::Changed(mode) = *event;
            cx.emit(AgentPanelEvent::ModeChanged { mode });
        });
        let input_sub =
            cx.subscribe_in(
                &input_state,
                window,
                |this, _, event, window, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter { shift, .. } if !*shift => {
                        this.submit_input(window, cx);
                    }
                    _ => {}
                },
            );

        Self {
            mode_menu,
            turn_state: AgentTurnState::Idle,
            rows: Vec::new(),
            entry_views: Vec::new(),
            scroller_state,
            input_state,
            panel_focus: cx.focus_handle().tab_stop(true),
            send_focus: cx.focus_handle().tab_stop(true),
            stop_focus: cx.focus_handle().tab_stop(true),
            settings_focus: cx.focus_handle().tab_stop(true),
            rendered_indices: Rc::new(RefCell::new(BTreeSet::new())),
            next_message_id: 1,
            overlay: false,
            on_close: None,
            on_open_settings: None,
            _subs: vec![mode_sub, input_sub],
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

    pub fn set_on_open_settings(
        &mut self,
        handler: impl Fn(&mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.on_open_settings = Some(Rc::new(handler));
        cx.notify();
    }

    pub fn settings_focus(&self) -> &FocusHandle {
        &self.settings_focus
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

    /// Replaces only the tool call / approval entries (legacy setter kept for existing callers).
    pub fn set_entries_state(&mut self, state: AgentPanelState, cx: &mut Context<Self>) {
        self.rows.clear();
        self.entry_views.clear();
        self.row_subs.clear();

        if let AgentPanelState::Filled(entries) = state {
            for entry in entries {
                self.push_entry(entry, cx);
            }
        }
        let count = self.rows.len();
        self.scroller_state.update(cx, |s, cx| s.reset(count, cx));
        cx.notify();
    }

    /// Replaces the entire conversation state, permission mode, and turn state.
    pub fn set_conversation_state(
        &mut self,
        state: AgentConversationState,
        cx: &mut Context<Self>,
    ) {
        self.mode_menu
            .update(cx, |menu, cx| menu.set_mode(state.mode, cx));
        self.turn_state = state.turn_state;
        self.rows.clear();
        self.entry_views.clear();
        self.row_subs.clear();

        for item in state.items {
            self.push_conversation_item(item, cx);
        }
        let count = self.rows.len();
        self.scroller_state.update(cx, |s, cx| {
            s.reset(count, cx);
            if count > 0 {
                s.scroll_to_end(cx);
            }
        });
        cx.notify();
    }

    /// Appends streaming text to the trailing agent text message, or starts a new one.
    pub fn append_agent_text(&mut self, delta: &str, cx: &mut Context<Self>) {
        if let Some(AgentConversationRow::AgentText {
            raw,
            escaped,
            wrapped_lines,
            ..
        }) = self.rows.last_mut()
        {
            raw.push_str(delta);
            let (new_escaped, new_wrapped) = escape_and_wrap(raw);
            *escaped = new_escaped;
            *wrapped_lines = new_wrapped;
            let last = self.rows.len() - 1;
            self.scroller_state.update(cx, |s, cx| {
                s.remeasure_items(last..last + 1, cx);
            });
            cx.notify();
            return;
        }

        let id = format!("agent-stream-{}", self.next_message_id);
        self.next_message_id += 1;
        let (escaped, wrapped_lines) = escape_and_wrap(delta);
        self.rows.push(AgentConversationRow::AgentText {
            id,
            raw: delta.to_owned(),
            escaped,
            wrapped_lines,
        });
        self.scroller_state.update(cx, |s, cx| {
            s.append(1, cx);
        });
        cx.notify();
    }

    pub fn set_turn_state(&mut self, state: AgentTurnState, cx: &mut Context<Self>) {
        self.turn_state = state;
        cx.notify();
    }

    pub fn submit_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn_state.is_running() {
            return;
        }
        let raw = self.input_state.read(cx).value().to_string();
        if raw.trim().is_empty() {
            return;
        }
        self.input_state
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.emit(AgentPanelEvent::SendMessage { text: raw });
        cx.notify();
    }

    pub fn stop_turn(&mut self, cx: &mut Context<Self>) {
        if !self.turn_state.is_running() {
            return;
        }
        cx.emit(AgentPanelEvent::StopTurn);
        cx.notify();
    }

    fn push_entry(&mut self, entry: AgentEntry, cx: &mut Context<Self>) {
        match entry {
            AgentEntry::ToolCall(item) => {
                self.push_conversation_item(ConversationItem::ToolCall(item), cx)
            }
            AgentEntry::Approval(request) => {
                self.push_conversation_item(ConversationItem::Approval(request), cx)
            }
        }
    }

    fn push_tool_call(
        &mut self,
        item: crate::components::agent_model::ToolCallItem,
        cx: &mut Context<Self>,
    ) {
        let row_ix = self.rows.len();
        let row = cx.new(|cx| ToolCallRow::new(item, cx));
        let scroller = self.scroller_state.clone();
        let sub = cx.subscribe(&row, move |_, _, event, cx| {
            let ToolCallRowEvent::ToggleExpanded { id } = event;
            scroller.update(cx, |s, cx| s.remeasure_items(row_ix..row_ix + 1, cx));
            cx.emit(AgentPanelEvent::ToggleToolCall { id: id.clone() });
        });
        self.rows.push(AgentConversationRow::ToolCall(row.clone()));
        self.entry_views.push(AgentEntryView::ToolCall(row));
        self.row_subs.push(sub);
    }

    fn push_approval(
        &mut self,
        request: crate::components::agent_model::ApprovalRequest,
        cx: &mut Context<Self>,
    ) {
        let card = cx.new(|cx| ApprovalCard::new(request, cx));
        let sub = cx.subscribe(&card, |_, _, event, cx| {
            let ApprovalCardEvent::Decision { id, decision } = event;
            cx.emit(AgentPanelEvent::ApprovalAction {
                id: id.clone(),
                decision: *decision,
            });
        });
        self.rows.push(AgentConversationRow::Approval(card.clone()));
        self.entry_views.push(AgentEntryView::Approval(card));
        self.row_subs.push(sub);
    }

    fn push_conversation_item(&mut self, item: ConversationItem, cx: &mut Context<Self>) {
        match item {
            ConversationItem::UserMessage { id, text } => {
                self.rows.push(prepare_user_message(id, text));
            }
            ConversationItem::AgentText { id, text } => {
                self.rows.push(prepare_agent_text(id, text));
            }
            ConversationItem::ToolCall(item) => self.push_tool_call(item, cx),
            ConversationItem::Approval(request) => self.push_approval(request, cx),
            ConversationItem::Question(request) => {
                self.rows.push(AgentConversationRow::Question {
                    request,
                    card: None,
                });
            }
            ConversationItem::EndLine { kind, detail } => {
                self.rows.push(prepare_end_line(kind, detail));
            }
        }
    }

    fn render_body(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        if self.rows.is_empty() {
            return render_empty_state(cx).into_any_element();
        }

        let entity = cx.entity().clone();
        let rendered_indices = self.rendered_indices.clone();
        let scroller = MessageScroller::new(
            "agent-conversation-scroller",
            self.scroller_state.clone(),
            move |ix, _, cx| {
                rendered_indices.borrow_mut().insert(ix);
                let theme = cx.theme().clone();
                render_conversation_row(ix, entity.read(cx).rows.get(ix), &theme)
            },
        )
        .with_jump_button_label("Jump to latest")
        .size_full();

        div()
            .id("agent-entry-list")
            .test_support()
            .role(Role::List)
            .aria_label("Agent conversation")
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(scroller)
            .into_any_element()
    }

    fn render_composer(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_running = self.turn_state.is_running();
        let input_empty = self.input_state.read(cx).value().trim().is_empty();
        let textarea = Textarea::new(&self.input_state)
            .accessibility_id("agent-input")
            .aria_label("Message to agent")
            .w_full()
            .min_w_0()
            .text_size(px(TYPE_DENSE_SIZE));
        let stop_btn = is_running.then(|| {
            Button::new("agent-stop")
                .small()
                .outline()
                .icon(LucideIcon::Square)
                .label("Stop")
                .accessibility_label("Stop turn")
                .track_focus(&self.stop_focus)
                .tab_stop(true)
                .on_click(cx.listener(|this, _, _, cx| this.stop_turn(cx)))
        });
        let send_disabled = is_running || input_empty;
        let send_btn = Button::new("agent-send")
            .small()
            .primary()
            .label("Send")
            .accessibility_label("Send message to agent");
        // A disabled Send button is not a Tab stop, so its handle is not tracked.
        let send_btn = if send_disabled {
            send_btn
        } else {
            send_btn.track_focus(&self.send_focus).tab_stop(true)
        }
        .disabled(send_disabled)
        .on_click(cx.listener(|this, _, window, cx| this.submit_input(window, cx)));

        render_composer_frame(
            textarea.into_any_element(),
            stop_btn.map(IntoElement::into_any_element),
            send_btn.into_any_element(),
            theme,
        )
    }
}

impl Render for AgentPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        fill_question_cards(&mut self.rows, &mut self.row_subs, window, cx);
        self.rendered_indices.borrow_mut().clear();
        let theme = cx.theme().clone();
        let header = render_agent_header(
            AgentHeaderProps {
                mode_menu: &self.mode_menu,
                settings_focus: &self.settings_focus,
                overlay: self.overlay,
                on_open_settings: self.on_open_settings.clone(),
                on_close: self.on_close.clone(),
            },
            cx,
        );
        let state_bar = render_turn_state_bar(self.turn_state, &theme);
        let body = self.render_body(cx);
        let composer = self.render_composer(&theme, cx);

        v_flex()
            .id("agent-panel")
            .test_support()
            .size_full()
            .min_w_0()
            .bg(theme.sidebar)
            .border_l_1()
            .border_color(theme.sidebar_border)
            .track_focus(&self.panel_focus)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .child(header)
            .child(state_bar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .child(body),
            )
            .child(composer)
    }
}
