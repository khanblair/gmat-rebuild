//! Question card: the agent asks the user to pick options or type an answer.

use std::collections::BTreeSet;

use gpui_kit::{
    AppContext as _, Context, ElementId, Entity, EventEmitter, FocusHandle, FontWeight, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Role,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, Theme,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Textarea, TextareaState},
        v_flex,
    },
    div, px,
};

use crate::{
    components::{
        question_model::{
            EscapedQuestion, MAX_TYPED_ANSWER_BYTES, QUESTION_CAPTION, QuestionAnswer,
            QuestionCardEvent, QuestionRequest, QuestionStatus, answer_from_input, clamp_bytes,
            escape_question,
        },
        safe_text::escape_visible_text,
    },
    tokens::{
        ICON_SMALL, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE,
    },
};

/// Renders one question from the agent. It sends one [`QuestionCardEvent::Answered`]
/// when the user answers, then shows the answer and takes no more input.
///
/// Enter and Space on the card itself pick nothing. Each option and the send button
/// are ordinary buttons, so Enter or Space on a focused one acts once, through the
/// click that gpui already sends.
pub struct QuestionCard {
    request: QuestionRequest,
    escaped: EscapedQuestion,
    /// Why the card cannot take answers, when the request failed validation.
    notice: Option<String>,
    selected: BTreeSet<usize>,
    input: Entity<TextareaState>,
    card_focus: FocusHandle,
    option_focus: Vec<FocusHandle>,
    send_focus: FocusHandle,
}

impl EventEmitter<QuestionCardEvent> for QuestionCard {}

impl QuestionCard {
    /// A request that fails validation starts expired, so nothing on it is clickable.
    pub fn new(mut request: QuestionRequest, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let notice = match request.validate() {
            Ok(()) => None,
            Err(error) => {
                request.status = QuestionStatus::Expired;
                Some(error.to_string())
            }
        };
        let escaped = escape_question(&request);
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 4)
                .placeholder("Or type your own answer")
        });
        let option_focus = (0..request.options.len())
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        Self {
            request,
            escaped,
            notice,
            selected: BTreeSet::new(),
            input,
            card_focus: cx.focus_handle().tab_stop(true),
            option_focus,
            send_focus: cx.focus_handle().tab_stop(true),
        }
    }

    pub fn request(&self) -> &QuestionRequest {
        &self.request
    }

    /// Option indices picked so far in a multi-select question, in order.
    pub fn selected(&self) -> Vec<usize> {
        self.selected.iter().copied().collect()
    }

    pub fn card_focus(&self) -> &FocusHandle {
        &self.card_focus
    }

    pub fn send_focus(&self) -> &FocusHandle {
        &self.send_focus
    }

    pub fn option_focus(&self, ix: usize) -> Option<&FocusHandle> {
        self.option_focus.get(ix)
    }

    pub fn input_state(&self) -> &Entity<TextareaState> {
        &self.input
    }

    /// Marks the card answered, expired, or open again. Only the turn owner calls this,
    /// for example when the turn stops or the window closes. Focus moves to the card,
    /// so no focused control is left behind.
    pub fn set_status(
        &mut self,
        status: QuestionStatus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.request.status = status;
        self.selected.clear();
        if !self.request.is_open() {
            self.card_focus.focus(window, cx);
        }
        cx.notify();
    }

    fn on_card_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Enter or Space on the card container must not pick an option.
        if self.card_focus.is_focused(window)
            && matches!(event.keystroke.key.as_str(), "enter" | "space")
        {
            cx.stop_propagation();
        }
    }

    /// Single-select: an option sends at once. Multi-select: an option toggles.
    fn choose(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.request.is_open() {
            return;
        }
        if self.request.multi_select {
            if !self.selected.remove(&ix) {
                self.selected.insert(ix);
            }
            cx.notify();
        } else {
            self.submit(
                QuestionAnswer {
                    chosen: vec![ix],
                    typed: None,
                },
                window,
                cx,
            );
        }
    }

    /// Sends the picks (multi-select) and the typed text, if any.
    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.input.read(cx).value().to_string();
        let chosen = self.selected();
        self.submit(answer_from_input(chosen, &typed), window, cx);
    }

    fn submit(&mut self, answer: QuestionAnswer, window: &mut Window, cx: &mut Context<Self>) {
        if !self.request.is_open() || self.request.check_answer(&answer).is_err() {
            return;
        }
        // Marking the card here stops a second press from sending a second answer.
        self.request.status = QuestionStatus::Answered(answer.clone());
        self.selected.clear();
        self.card_focus.focus(window, cx);
        cx.emit(QuestionCardEvent::Answered {
            id: self.request.id.clone(),
            answer,
        });
        cx.notify();
    }

    fn can_send(&self, cx: &Context<Self>) -> bool {
        let typed = !self.input.read(cx).value().trim().is_empty();
        typed || !self.selected.is_empty()
    }

    fn status_look(&self, theme: &Theme) -> (LucideIcon, Hsla) {
        match self.request.status {
            QuestionStatus::Open => (LucideIcon::CircleQuestionMark, theme.foreground),
            QuestionStatus::Answered(_) => (LucideIcon::CircleCheck, theme.foreground),
            QuestionStatus::Expired => (LucideIcon::CircleDashed, theme.muted_foreground),
        }
    }

    fn render_header(&self, theme: &Theme) -> impl IntoElement {
        let (status_icon, status_color) = self.status_look(theme);
        let title = if self.request.multi_select {
            "Question, pick any"
        } else {
            "Question"
        };
        h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(px(SPACE_2))
            .px(px(SPACE_3))
            .py(px(SPACE_2))
            .bg(theme.muted)
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .items_center()
                    .gap(px(SPACE_1))
                    .child(
                        Icon::new(LucideIcon::CircleQuestionMark)
                            .with_size(px(ICON_SMALL))
                            .text_color(theme.foreground),
                    )
                    .child(
                        div()
                            .text_size(px(TYPE_LABEL_SIZE))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.foreground)
                            .child(title),
                    ),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap(px(SPACE_1))
                    .child(
                        Icon::new(status_icon)
                            .with_size(px(ICON_SMALL))
                            .text_color(status_color),
                    )
                    .child(
                        div()
                            .text_size(px(TYPE_LABEL_SIZE))
                            .text_color(status_color)
                            .child(self.request.status.label()),
                    ),
            )
    }

    fn render_body(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut body = v_flex()
            .w_full()
            .min_w_0()
            .px(px(SPACE_3))
            .py(px(SPACE_2))
            .gap(px(SPACE_2))
            .child(note(QUESTION_CAPTION.to_owned(), theme.muted_foreground))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .whitespace_normal()
                    .text_size(px(TYPE_DENSE_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(self.escaped.question.clone()),
            );
        if self.escaped.had_escaped {
            body = body.child(note(
                "Control and direction characters are escaped.".to_owned(),
                theme.muted_foreground,
            ));
        }
        if let Some(reason) = &self.notice {
            body = body.child(note(
                format!("This question cannot take answers. {reason}"),
                theme.danger,
            ));
        }
        if self.request.is_open() {
            body.child(self.render_options(theme, cx))
                .child(self.render_answer_box(theme, cx))
        } else {
            body.children(
                answer_lines(&self.request.status, &self.escaped.options)
                    .into_iter()
                    .map(|line| note(line, theme.foreground)),
            )
        }
    }

    fn render_options(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        v_flex().w_full().min_w_0().gap(px(SPACE_2)).children(
            self.escaped
                .options
                .iter()
                .enumerate()
                .map(|(ix, option)| self.render_option(ix, option, theme, cx)),
        )
    }

    fn render_option(
        &self,
        ix: usize,
        option: &(String, String),
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (label, description) = (option.0.as_str(), option.1.as_str());
        let id = &self.request.id;
        let picked = self.selected.contains(&ix);
        let accessible = if picked {
            format!("{label}, picked")
        } else {
            label.to_owned()
        };
        let button = Button::new(ElementId::Name(format!("question-option-{id}-{ix}").into()))
            .small()
            .label(label.to_owned())
            .accessibility_label(accessible)
            .track_focus(&self.option_focus[ix])
            .tab_stop(true)
            .on_click(cx.listener(move |this, _, window, cx| this.choose(ix, window, cx)));
        let button = if picked {
            button.primary()
        } else {
            button.outline()
        };
        v_flex()
            .w_full()
            .min_w_0()
            .gap(px(SPACE_1))
            .child(button)
            .children(
                (!description.is_empty())
                    .then(|| note(description.to_owned(), theme.muted_foreground)),
            )
    }

    fn render_answer_box(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = &self.request.id;
        let enabled = self.can_send(cx);
        let textarea = Textarea::new(&self.input)
            .accessibility_id(format!("question-input-{id}"))
            .aria_label("Your own answer")
            .w_full()
            .min_w_0()
            .text_size(px(TYPE_DENSE_SIZE));
        let send = Button::new(ElementId::Name(format!("question-send-{id}").into()))
            .small()
            .primary()
            .label("Send answer")
            .accessibility_label("Send answer")
            .disabled(!enabled);
        // A disabled Send button is not a Tab stop, so its handle is not tracked.
        let send = (if enabled {
            send.track_focus(&self.send_focus).tab_stop(true)
        } else {
            send
        })
        .on_click(cx.listener(|this, _, window, cx| this.send(window, cx)));
        v_flex()
            .w_full()
            .min_w_0()
            .gap(px(SPACE_2))
            .pt(px(SPACE_2))
            .border_t_1()
            .border_color(theme.border)
            .child(textarea)
            .child(h_flex().w_full().justify_end().child(send))
    }
}

/// Lines that show the outcome of a closed card. They are escaped and bounded.
fn answer_lines(status: &QuestionStatus, options: &[(String, String)]) -> Vec<String> {
    match status {
        QuestionStatus::Open => Vec::new(),
        QuestionStatus::Expired => vec!["The turn ended before you answered.".to_owned()],
        QuestionStatus::Answered(answer) => {
            let mut lines = Vec::new();
            let labels: Vec<&str> = answer
                .chosen
                .iter()
                .filter_map(|&ix| options.get(ix))
                .map(|(label, _)| label.as_str())
                .collect();
            if !labels.is_empty() {
                lines.push(format!("Chosen: {}", labels.join(", ")));
            }
            if let Some(text) = &answer.typed {
                let shown = clamp_bytes(&escape_visible_text(text).text, MAX_TYPED_ANSWER_BYTES);
                lines.push(format!("Typed: {shown}"));
            }
            lines
        }
    }
}

fn note(text: String, color: Hsla) -> impl IntoElement {
    div()
        .w_full()
        .min_w_0()
        .whitespace_normal()
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(color)
        .child(text)
}

impl Render for QuestionCard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let on_card_key_down = cx.listener(Self::on_card_key_down);
        let label = format!(
            "Question, {}, {}",
            self.escaped.question,
            self.request.status.label()
        );
        v_flex()
            .id(ElementId::Name(
                format!("question-card-{}", self.request.id).into(),
            ))
            .test_support()
            .role(Role::Group)
            .aria_label(label)
            .w_full()
            .min_w_0()
            .rounded(px(RADIUS_CONTROL))
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .overflow_hidden()
            .track_focus(&self.card_focus)
            .tab_stop(true)
            .focus_visible(|style| style.border_2().border_color(theme.ring))
            .on_key_down(on_card_key_down)
            .child(self.render_header(&theme))
            .child(self.render_body(&theme, cx))
    }
}
