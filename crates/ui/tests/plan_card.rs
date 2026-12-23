//! Window tests for the plan card: Enter or Space on each button answers once, and a card that
//! is no longer open answers nothing.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::*;
use gpui_kit::{Entity, Subscription, TestAppContext, VisualTestContext};
use ui::components::{PlanCard, PlanCardEvent, PlanRequest, PlanStatus};

type Events = Rc<RefCell<Vec<PlanCardEvent>>>;

/// Records every event the card emits. Keep the subscription alive while recording.
fn record(cx: &mut VisualTestContext, card: &Entity<PlanCard>) -> (Events, Subscription) {
    let events: Events = Rc::default();
    let captured = events.clone();
    let sub = cx.update(|_, app| {
        app.subscribe(card, move |_, event: &PlanCardEvent, _| {
            captured.borrow_mut().push(event.clone());
        })
    });
    (events, sub)
}

fn request(status: PlanStatus) -> PlanRequest {
    PlanRequest {
        id: "plan-1".to_owned(),
        text: "Read the mission.\nThen edit it.".to_owned(),
        status,
    }
}

#[gpui_kit::test]
fn enter_on_approve_plan_emits_one_approval(cx: &mut TestAppContext) {
    let (card, cx) = open_in_root(cx, |_, cx| PlanCard::new(request(PlanStatus::Waiting), cx));
    let (events, _sub) = record(cx, &card);
    let approve = cx.update(|_, app| card.read(app).approve_focus().clone());
    focus_on(cx, &approve);

    press(cx, "enter");
    assert_eq!(
        *events.borrow(),
        vec![PlanCardEvent::Approve {
            id: "plan-1".to_owned()
        }],
        "one Enter approves once"
    );
}

#[gpui_kit::test]
fn space_on_keep_planning_emits_one_keep_planning(cx: &mut TestAppContext) {
    let (card, cx) = open_in_root(cx, |_, cx| PlanCard::new(request(PlanStatus::Waiting), cx));
    let (events, _sub) = record(cx, &card);
    let keep = cx.update(|_, app| card.read(app).keep_focus().clone());
    focus_on(cx, &keep);

    press(cx, "space");
    assert_eq!(
        *events.borrow(),
        vec![PlanCardEvent::KeepPlanning {
            id: "plan-1".to_owned()
        }],
        "one Space keeps planning once"
    );
}

#[gpui_kit::test]
fn a_card_that_is_no_longer_open_emits_nothing(cx: &mut TestAppContext) {
    let (card, cx) = open_in_root(cx, |_, cx| PlanCard::new(request(PlanStatus::Expired), cx));
    let (events, _sub) = record(cx, &card);
    let keep = cx.update(|_, app| card.read(app).keep_focus().clone());
    focus_on(cx, &keep);

    press(cx, "enter");
    assert!(events.borrow().is_empty(), "a closed card answers nothing");
}
