//! Window tests for question cards in the agent conversation: a card is built on the first
//! render, it shows the status the conversation holds, and a choice made on it reaches the
//! panel as `AgentPanelEvent::QuestionAnswered`.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::*;
use gpui_kit::{
    Entity, FocusHandle, Focusable as _, Subscription, TestAppContext, VisualTestContext,
};
use ui::components::{
    AgentConversationState, AgentPanel, AgentPanelEvent, AgentTurnState, ConversationItem,
    QuestionAnswer, QuestionCard, QuestionOption, QuestionRequest, QuestionStatus,
};

type Events = Rc<RefCell<Vec<AgentPanelEvent>>>;

fn option(label: &str) -> QuestionOption {
    QuestionOption {
        label: label.to_owned(),
        description: format!("About {label}"),
    }
}

fn question(multi: bool, status: QuestionStatus) -> ConversationItem {
    let options = vec![option("LEO"), option("GEO"), option("Lunar")];
    let mut request =
        QuestionRequest::new("q-1", "Which orbit?", options, multi).expect("valid request");
    request.status = status;
    ConversationItem::Question(request)
}

/// Opens an agent panel with one question, renders it, and records the panel's events.
fn open_question(
    cx: &mut TestAppContext,
    item: ConversationItem,
) -> (
    Entity<AgentPanel>,
    Entity<QuestionCard>,
    Events,
    Subscription,
    &mut VisualTestContext,
) {
    let (panel, visual) = open_in_root(cx, AgentPanel::new);
    let events: Events = Rc::default();
    let captured = events.clone();
    let state = AgentConversationState {
        mode: Default::default(),
        turn_state: AgentTurnState::AwaitingAnswer,
        items: vec![item],
    };
    // The subscription must live as long as the test, or no event is recorded.
    let sub = visual.update(|_, app| {
        let sub = app.subscribe(&panel, move |_, event: &AgentPanelEvent, _| {
            captured.borrow_mut().push(event.clone());
        });
        panel.update(app, |panel, cx| panel.set_conversation_state(state, cx));
        sub
    });
    settle(visual);
    let cards = visual.update(|_, app| panel.read(app).question_cards());
    assert_eq!(cards.len(), 1, "one card for one question");
    let card = cards[0].clone();
    (panel, card, events, sub, visual)
}

fn card_status(cx: &mut VisualTestContext, card: &Entity<QuestionCard>) -> QuestionStatus {
    cx.update(|_, app| card.read(app).request().status.clone())
}

fn option_focus(cx: &mut VisualTestContext, card: &Entity<QuestionCard>, ix: usize) -> FocusHandle {
    cx.update(|_, app| {
        card.read(app)
            .option_focus(ix)
            .expect("option focus")
            .clone()
    })
}

fn send_focus(cx: &mut VisualTestContext, card: &Entity<QuestionCard>) -> FocusHandle {
    cx.update(|_, app| card.read(app).send_focus().clone())
}

fn answered(events: &Events) -> Vec<AgentPanelEvent> {
    events.borrow().clone()
}

#[gpui_kit::test]
fn open_question_gets_a_live_card_after_render(cx: &mut TestAppContext) {
    let (_panel, card, _events, _sub, cx) =
        open_question(cx, question(false, QuestionStatus::Open));
    assert_eq!(card_status(cx, &card), QuestionStatus::Open);
}

#[gpui_kit::test]
fn answered_question_keeps_its_answer_on_screen(cx: &mut TestAppContext) {
    let answer = QuestionAnswer {
        chosen: vec![1],
        typed: None,
    };
    let status = QuestionStatus::Answered(answer.clone());
    let (_panel, card, _events, _sub, cx) = open_question(cx, question(false, status.clone()));
    assert_eq!(card_status(cx, &card), status);
}

#[gpui_kit::test]
fn expired_question_takes_no_answers(cx: &mut TestAppContext) {
    let (_panel, card, events, _sub, cx) =
        open_question(cx, question(false, QuestionStatus::Expired));
    assert_eq!(card_status(cx, &card), QuestionStatus::Expired);
    let focus = card_status_focus(cx, &card);
    focus_on(cx, &focus);
    press(cx, "enter");
    assert!(
        answered(&events).is_empty(),
        "an expired card sends nothing"
    );
}

fn card_status_focus(cx: &mut VisualTestContext, card: &Entity<QuestionCard>) -> FocusHandle {
    cx.update(|_, app| card.read(app).card_focus().clone())
}

#[gpui_kit::test]
fn enter_on_an_option_sends_one_choice_to_the_panel(cx: &mut TestAppContext) {
    let (_panel, card, events, _sub, cx) = open_question(cx, question(false, QuestionStatus::Open));
    let focus = option_focus(cx, &card, 1);
    focus_on(cx, &focus);
    press(cx, "enter");
    assert_eq!(
        answered(&events),
        vec![AgentPanelEvent::QuestionAnswered {
            id: "q-1".to_owned(),
            answer: QuestionAnswer {
                chosen: vec![1],
                typed: None,
            },
        }]
    );
    assert_eq!(
        card_status(cx, &card),
        QuestionStatus::Answered(QuestionAnswer {
            chosen: vec![1],
            typed: None,
        })
    );
}

#[gpui_kit::test]
fn enter_on_the_card_itself_picks_nothing(cx: &mut TestAppContext) {
    let (_panel, card, events, _sub, cx) = open_question(cx, question(false, QuestionStatus::Open));
    let focus = card_status_focus(cx, &card);
    focus_on(cx, &focus);
    press(cx, "enter");
    press(cx, "space");
    assert!(
        answered(&events).is_empty(),
        "Enter on the card picks nothing"
    );
    assert_eq!(card_status(cx, &card), QuestionStatus::Open);
}

#[gpui_kit::test]
fn several_options_are_sent_together(cx: &mut TestAppContext) {
    let (_panel, card, events, _sub, cx) = open_question(cx, question(true, QuestionStatus::Open));
    let focus = option_focus(cx, &card, 0);
    focus_on(cx, &focus);
    press(cx, "space");
    let focus = option_focus(cx, &card, 2);
    focus_on(cx, &focus);
    press(cx, "enter");
    assert!(
        answered(&events).is_empty(),
        "picks wait for the send button"
    );

    let focus = send_focus(cx, &card);
    focus_on(cx, &focus);
    press(cx, "enter");
    assert_eq!(
        answered(&events),
        vec![AgentPanelEvent::QuestionAnswered {
            id: "q-1".to_owned(),
            answer: QuestionAnswer {
                chosen: vec![0, 2],
                typed: None,
            },
        }]
    );
}

#[gpui_kit::test]
fn typed_answer_is_sent_trimmed_to_the_panel(cx: &mut TestAppContext) {
    let (_panel, card, events, _sub, cx) = open_question(cx, question(false, QuestionStatus::Open));
    let input = cx.update(|_, app| card.read(app).input_state().clone());
    let input_focus = cx.update(|_, app| input.read(app).focus_handle(app));
    focus_on(cx, &input_focus);
    cx.simulate_input("  Use a Hohmann transfer  ");
    settle(cx);

    let focus = send_focus(cx, &card);
    focus_on(cx, &focus);
    press(cx, "enter");
    assert_eq!(
        answered(&events),
        vec![AgentPanelEvent::QuestionAnswered {
            id: "q-1".to_owned(),
            answer: QuestionAnswer {
                chosen: Vec::new(),
                typed: Some("Use a Hohmann transfer".to_owned()),
            },
        }]
    );
}
