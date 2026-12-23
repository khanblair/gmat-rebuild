//! Window tests for the thinking effort menu and the thinking row. Enter and Space act once
//! each, as in `key_activation.rs`. A row opens on one press and closes on the next.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::*;
use gpui_kit::{Entity, EventEmitter, Subscription, TestAppContext, VisualTestContext};
use ui::components::{
    ThinkingEffort, ThinkingMenu, ThinkingMenuEvent, ThinkingRow, ThinkingRowEvent,
};

type Events<E> = Rc<RefCell<Vec<E>>>;

/// Records every event that `entity` emits. Keep the subscription alive while recording.
fn record<T, E>(cx: &mut VisualTestContext, entity: &Entity<T>) -> (Events<E>, Subscription)
where
    T: EventEmitter<E> + 'static,
    E: Clone + 'static,
{
    let events: Events<E> = Rc::default();
    let captured = events.clone();
    let sub = cx.update(|_, app| {
        app.subscribe(entity, move |_, event: &E, _| {
            captured.borrow_mut().push(event.clone());
        })
    });
    (events, sub)
}

#[gpui_kit::test]
fn thinking_menu_enter_opens_and_enter_on_an_option_selects_it_once(cx: &mut TestAppContext) {
    let (menu, cx) = open_in_root(cx, |_, cx| ThinkingMenu::new(ThinkingEffort::Default, cx));
    let (events, _sub) = record::<_, ThinkingMenuEvent>(cx, &menu);
    let trigger = cx.update(|_, app| menu.read(app).trigger_focus().clone());
    focus_on(cx, &trigger);

    press(cx, "enter");
    assert!(
        cx.update(|_, app| menu.read(app).is_open()),
        "Enter opens the menu"
    );

    press(cx, "down");
    press(cx, "enter");
    assert_eq!(
        cx.update(|_, app| menu.read(app).effort()),
        ThinkingEffort::Low
    );
    assert_eq!(
        *events.borrow(),
        vec![ThinkingMenuEvent::Changed(ThinkingEffort::Low)],
        "one Enter selects once"
    );
    assert!(!cx.update(|_, app| menu.read(app).is_open()));
}

#[gpui_kit::test]
fn thinking_menu_choosing_the_same_effort_emits_nothing(cx: &mut TestAppContext) {
    let (menu, cx) = open_in_root(cx, |_, cx| ThinkingMenu::new(ThinkingEffort::High, cx));
    let (events, _sub) = record::<_, ThinkingMenuEvent>(cx, &menu);
    let trigger = cx.update(|_, app| menu.read(app).trigger_focus().clone());
    focus_on(cx, &trigger);

    press(cx, "space");
    press(cx, "end");
    press(cx, "space");
    assert_eq!(
        cx.update(|_, app| menu.read(app).effort()),
        ThinkingEffort::High
    );
    assert!(events.borrow().is_empty());
}

#[gpui_kit::test]
fn thinking_row_enter_toggles_once_and_space_toggles_back(cx: &mut TestAppContext) {
    let (row, cx) = open_in_root(cx, |_, cx| {
        ThinkingRow::new("Checking the transfer window.".to_owned(), cx)
    });
    let (events, _sub) = record::<_, ThinkingRowEvent>(cx, &row);
    let focus = cx.update(|_, app| row.read(app).focus_handle().clone());
    focus_on(cx, &focus);

    press(cx, "enter");
    assert!(
        cx.update(|_, app| row.read(app).is_expanded()),
        "Enter opens the row"
    );
    assert_eq!(events.borrow().len(), 1, "one Enter emits one toggle");

    press(cx, "space");
    assert!(
        !cx.update(|_, app| row.read(app).is_expanded()),
        "Space closes it"
    );
    assert_eq!(events.borrow().len(), 2);
}
