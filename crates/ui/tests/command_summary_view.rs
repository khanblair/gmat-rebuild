//! Window tests for the command summary view: its four states, the coordinate system picker and
//! keyboard reach of the text area. Each test runs the view inside `Root`.

mod common;

use std::{cell::RefCell, rc::Rc};

use common::*;
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, Render, Subscription, TestAppContext,
    VisualTestContext, Window, base::Root, px, size, test::TestQueryExt as _,
};
use ui::components::{CommandSummaryEvent, CommandSummaryState, CommandSummaryView};

type Events = Rc<RefCell<Vec<CommandSummaryEvent>>>;

struct Harness {
    view: Entity<CommandSummaryView>,
    _sub: Subscription,
}

impl Harness {
    fn new(view: Entity<CommandSummaryView>, events: Events, cx: &mut Context<Self>) -> Self {
        let sub = cx.subscribe(&view, move |_, _, event: &CommandSummaryEvent, _| {
            events.borrow_mut().push(event.clone());
        });
        Self { view, _sub: sub }
    }
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.view.clone()
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<CommandSummaryView>, Events, &mut VisualTestContext) {
    setup(cx);
    let events: Events = Rc::default();
    let mut slot: Option<Entity<CommandSummaryView>> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| CommandSummaryView::new(window, cx));
        slot = Some(view.clone());
        let harness = cx.new(|cx| Harness::new(view, events.clone(), cx));
        Root::new(harness, window, cx)
    });
    visual.simulate_resize(size(px(960.0), px(640.0)));
    settle(visual);
    (slot.expect("view created"), events, visual)
}

fn set_state(
    cx: &mut VisualTestContext,
    view: &Entity<CommandSummaryView>,
    state: CommandSummaryState,
) {
    cx.update(|window, app| {
        view.update(app, |view, cx| view.set_state(state, window, cx));
    });
    settle(cx);
}

fn systems(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[gpui_kit::test]
fn a_new_view_is_empty_with_nothing_to_pick(cx: &mut TestAppContext) {
    let (view, events, cx) = open(cx);
    cx.update(|_, app| {
        let view = view.read(app);
        assert_eq!(view.state(), &CommandSummaryState::Empty);
        assert_eq!(view.coordinate_system(), None);
        assert!(view.coordinate_systems().is_empty());
    });
    assert!(events.borrow().is_empty());
}

#[gpui_kit::test]
fn loading_and_error_states_are_shown_as_given(cx: &mut TestAppContext) {
    let (view, _events, cx) = open(cx);
    set_state(cx, &view, CommandSummaryState::Loading);
    cx.update(|_, app| assert_eq!(view.read(app).state(), &CommandSummaryState::Loading));
    set_state(
        cx,
        &view,
        CommandSummaryState::Error("Propagator Prop1 has no force model".to_owned()),
    );
    cx.update(|_, app| {
        assert_eq!(
            view.read(app).state(),
            &CommandSummaryState::Error("Propagator Prop1 has no force model".to_owned())
        );
    });
}

#[gpui_kit::test]
fn filled_state_loads_the_text_into_the_read_only_area(cx: &mut TestAppContext) {
    let (view, _events, cx) = open(cx);
    let text = "Sat.X = 7000.0 km\nSat.Y = 0.0 km\nSat.Z = 0.0 km";
    set_state(cx, &view, CommandSummaryState::Filled(text.to_owned()));
    cx.update(|_, app| {
        assert_eq!(view.read(app).text(app), text);
        assert_eq!(
            view.read(app).state(),
            &CommandSummaryState::Filled(text.to_owned())
        );
    });
}

#[gpui_kit::test]
fn the_text_area_is_reached_by_tab(cx: &mut TestAppContext) {
    let (view, _events, cx) = open(cx);
    set_state(
        cx,
        &view,
        CommandSummaryState::Filled("Sat.X = 1 km".to_owned()),
    );
    let focus = cx.update(|_, app| view.read(app).text_focus(app));
    assert!(tab_reaches(cx, &focus), "Tab reaches the summary text");
}

#[gpui_kit::test]
fn the_first_coordinate_system_is_chosen_unless_the_caller_picks_one(cx: &mut TestAppContext) {
    let (view, events, cx) = open(cx);
    cx.update(|_, app| {
        view.update(app, |view, cx| {
            view.set_coordinate_systems(systems(&["EarthMJ2000Eq", "EarthFixed"]), None, cx);
        });
    });
    cx.update(|_, app| {
        assert_eq!(view.read(app).coordinate_system(), Some("EarthMJ2000Eq"));
    });
    cx.update(|_, app| {
        view.update(app, |view, cx| {
            view.set_coordinate_systems(
                systems(&["EarthMJ2000Eq", "EarthFixed"]),
                Some("EarthFixed".to_owned()),
                cx,
            );
        });
    });
    cx.update(|_, app| assert_eq!(view.read(app).coordinate_system(), Some("EarthFixed")));
    assert!(
        events.borrow().is_empty(),
        "the caller's own change sends no event"
    );
}

#[gpui_kit::test]
fn picking_another_coordinate_system_emits_one_event_and_ignores_repeats(cx: &mut TestAppContext) {
    let (view, events, cx) = open(cx);
    cx.update(|_, app| {
        view.update(app, |view, cx| {
            view.set_coordinate_systems(systems(&["EarthMJ2000Eq", "EarthFixed"]), None, cx);
        });
    });
    cx.update(|_, app| {
        view.update(app, |view, cx| {
            view.choose_coordinate_system("EarthFixed", cx)
        });
    });
    cx.update(|_, app| {
        view.update(app, |view, cx| {
            view.choose_coordinate_system("EarthFixed", cx)
        });
    });
    assert_eq!(
        events.borrow().clone(),
        vec![CommandSummaryEvent::CoordinateSystemChanged {
            name: "EarthFixed".to_owned()
        }]
    );
    cx.update(|_, app| {
        view.update(app, |view, cx| {
            view.choose_coordinate_system("NotInList", cx)
        });
    });
    assert_eq!(
        events.borrow().len(),
        1,
        "a name outside the list is ignored"
    );
    cx.update(|_, app| assert_eq!(view.read(app).coordinate_system(), Some("EarthFixed")));
}

#[gpui_kit::test]
fn coordinate_system_picker_has_a_visible_label(cx: &mut TestAppContext) {
    let (view, _events, cx) = open(cx);
    cx.update(|window, _| {
        assert!(
            window.try_find_by_label("Coordinate system").is_none(),
            "no label is shown without coordinate systems"
        );
    });
    cx.update(|_, app| {
        view.update(app, |view, cx| {
            view.set_coordinate_systems(systems(&["EarthMJ2000Eq", "EarthFixed"]), None, cx);
        });
    });
    settle(cx);
    cx.update(|window, _| {
        assert!(
            window.find_by_label("Coordinate system").visible(),
            "the label is shown above the systems"
        );
    });
}
