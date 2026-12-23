//! Window tests for the question card: picks, multi-select, typed text, closed cards, and
//! Enter or Space on the card itself.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::*;
use gpui_kit::{Entity, FocusHandle, Focusable, Subscription, TestAppContext, VisualTestContext};
use ui::components::{
    QuestionAnswer, QuestionCard, QuestionCardEvent, QuestionOption, QuestionRequest,
    QuestionStatus,
};

type Events = Rc<RefCell<Vec<QuestionCardEvent>>>;

/// Records every event that `card` emits. Keep the subscription alive while recording.
fn record(cx: &mut VisualTestContext, card: &Entity<QuestionCard>) -> (Events, Subscription) {
    let events: Events = Rc::default();
    let captured = events.clone();
    let sub = cx.update(|_, app| {
        app.subscribe(card, move |_, event: &QuestionCardEvent, _| {
            captured.borrow_mut().push(event.clone());
        })
    });
    (events, sub)
}

fn option(label: &str) -> QuestionOption {
    QuestionOption {
        label: label.to_owned(),
        description: format!("About {label}"),
    }
}

fn request(multi: bool) -> QuestionRequest {
    let options = vec![option("LEO"), option("GTO"), option("Lunar")];
    QuestionRequest::new("q-1", "Which orbit?", options, multi).expect("valid request")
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

fn card_focus(cx: &mut VisualTestContext, card: &Entity<QuestionCard>) -> FocusHandle {
    cx.update(|_, app| card.read(app).card_focus().clone())
}

fn answered(id: &str, chosen: Vec<usize>, typed: Option<&str>) -> QuestionCardEvent {
    QuestionCardEvent::Answered {
        id: id.to_owned(),
        answer: QuestionAnswer {
            chosen,
            typed: typed.map(str::to_owned),
        },
    }
}

#[gpui_kit::test]
fn enter_on_an_option_sends_its_index_once(cx: &mut TestAppContext) {
    let (card, cx) = open_in_root(cx, |window, cx| {
        QuestionCard::new(request(false), window, cx)
    });
    let (events, _sub) = record(cx, &card);
    let focus = option_focus(cx, &card, 1);
    focus_on(cx, &focus);

    press(cx, "enter");
    assert_eq!(*events.borrow(), vec![answered("q-1", vec![1], None)]);
    assert!(cx.update(|_, app| !card.read(app).request().is_open()));

    // The answered card is closed: a second Enter on the card sends nothing.
    let focus = card_focus(cx, &card);
    focus_on(cx, &focus);
    press(cx, "enter");
    assert_eq!(
        events.borrow().len(),
        1,
        "a closed card sends no second answer"
    );
}

#[gpui_kit::test]
fn multi_select_toggles_then_send_sends_every_pick(cx: &mut TestAppContext) {
    let (card, cx) = open_in_root(cx, |window, cx| {
        QuestionCard::new(request(true), window, cx)
    });
    let (events, _sub) = record(cx, &card);

    let focus = option_focus(cx, &card, 0);

    focus_on(cx, &focus);
    press(cx, "space");
    let focus = option_focus(cx, &card, 2);
    focus_on(cx, &focus);
    press(cx, "enter");
    assert!(
        events.borrow().is_empty(),
        "toggling an option sends nothing"
    );
    assert_eq!(cx.update(|_, app| card.read(app).selected()), vec![0, 2]);

    let focus = send_focus(cx, &card);

    focus_on(cx, &focus);
    press(cx, "enter");
    assert_eq!(*events.borrow(), vec![answered("q-1", vec![0, 2], None)]);
}

#[gpui_kit::test]
fn typed_text_alone_is_sent_trimmed(cx: &mut TestAppContext) {
    let (card, cx) = open_in_root(cx, |window, cx| {
        QuestionCard::new(request(false), window, cx)
    });
    let (events, _sub) = record(cx, &card);
    let input = cx.update(|_, app| card.read(app).input_state().clone());
    let input_focus = cx.update(|_, app| input.read(app).focus_handle(app));
    focus_on(cx, &input_focus);
    cx.simulate_input("  Use a Hohmann transfer  ");
    settle(cx);

    let focus = send_focus(cx, &card);

    focus_on(cx, &focus);
    press(cx, "enter");
    assert_eq!(
        *events.borrow(),
        vec![answered("q-1", vec![], Some("Use a Hohmann transfer"))]
    );
}

#[gpui_kit::test]
fn enter_and_space_on_the_card_pick_nothing(cx: &mut TestAppContext) {
    let (card, cx) = open_in_root(cx, |window, cx| {
        QuestionCard::new(request(false), window, cx)
    });
    let (events, _sub) = record(cx, &card);
    let focus = card_focus(cx, &card);
    focus_on(cx, &focus);

    press(cx, "enter");
    press(cx, "space");
    assert!(
        events.borrow().is_empty(),
        "keys on the card container pick nothing"
    );
    assert!(cx.update(|_, app| card.read(app).request().is_open()));
}

#[gpui_kit::test]
fn expired_card_takes_no_answer(cx: &mut TestAppContext) {
    let (card, cx) = open_in_root(cx, |window, cx| {
        QuestionCard::new(request(false), window, cx)
    });
    let (events, _sub) = record(cx, &card);
    cx.update(|window, app| {
        card.update(app, |card, cx| {
            card.set_status(QuestionStatus::Expired, window, cx);
        });
    });
    settle(cx);
    let focus = card_focus(cx, &card);
    focus_on(cx, &focus);

    press(cx, "enter");
    assert!(events.borrow().is_empty(), "an expired card sends nothing");
    assert_eq!(
        cx.update(|_, app| card.read(app).request().status.clone()),
        QuestionStatus::Expired
    );
}

#[gpui_kit::test]
fn invalid_request_starts_expired_and_takes_no_answer(cx: &mut TestAppContext) {
    let mut bad = request(false);
    bad.options.truncate(1);
    let (card, cx) = open_in_root(cx, |window, cx| QuestionCard::new(bad, window, cx));
    let (events, _sub) = record(cx, &card);
    assert_eq!(
        cx.update(|_, app| card.read(app).request().status.clone()),
        QuestionStatus::Expired
    );
    let focus = card_focus(cx, &card);
    focus_on(cx, &focus);
    press(cx, "enter");
    assert!(events.borrow().is_empty());
}
