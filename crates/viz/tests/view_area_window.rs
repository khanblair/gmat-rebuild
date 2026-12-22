//! Window tests for `ViewArea`: the empty state, the panels drawn for each open view,
//! maximise and restore, the close event, the active view and Tab order through the
//! title bar buttons.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{
    AppContext as _, ElementId, Entity, IntoElement, ParentElement as _, TestAppContext,
    VisualTestContext, base::Root, div, px, size, test::TestWindowExt as _,
};
use viz::{AreaPanel, LayoutMode, PanelControl, ViewArea, ViewAreaEvent};

fn panel(title: &'static str) -> AreaPanel {
    AreaPanel::new(title, move || div().child(title).into_any_element())
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn open_area(cx: &mut TestAppContext) -> (Entity<ViewArea>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        cx.set_reduce_motion(true);
    });
    let mut area: Option<Entity<ViewArea>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let entity = cx.new(ViewArea::new);
        area = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    visual_cx.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual_cx);
    (area.expect("area created"), visual_cx)
}

fn update_area(
    cx: &mut VisualTestContext,
    area: &Entity<ViewArea>,
    change: impl FnOnce(&mut ViewArea, &mut gpui_kit::Context<ViewArea>),
) {
    cx.update(|_, app| area.update(app, change));
    settle(cx);
}

fn has_element(cx: &mut VisualTestContext, id: &'static str) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

fn has_panel(cx: &mut VisualTestContext, index: usize) -> bool {
    let id = ElementId::Name(format!("view-area-panel-{index}").into());
    cx.update(|window, _| window.try_find(id).is_some())
}

fn focus_control(
    cx: &mut VisualTestContext,
    area: &Entity<ViewArea>,
    index: usize,
    control: PanelControl,
) {
    cx.update(|window, app| {
        assert!(area.update(app, |a, cx| a.focus_control(index, control, window, cx)));
    });
    settle(cx);
}

fn focused_id(cx: &mut VisualTestContext) -> Option<gpui_kit::FocusHandle> {
    cx.update(|window, app| window.focused(app))
}

fn press(cx: &mut VisualTestContext, key: &str) {
    cx.update(|window, app| window.press(key, app));
    settle(cx);
}

fn mode(cx: &mut VisualTestContext, area: &Entity<ViewArea>) -> LayoutMode {
    cx.update(|_, app| area.read(app).layout().mode())
}

fn active(cx: &mut VisualTestContext, area: &Entity<ViewArea>) -> Option<usize> {
    cx.update(|_, app| area.read(app).layout().active())
}

fn count(cx: &mut VisualTestContext, area: &Entity<ViewArea>) -> usize {
    cx.update(|_, app| area.read(app).layout().count())
}

fn subscribe_events(
    cx: &mut VisualTestContext,
    area: &Entity<ViewArea>,
) -> (Rc<RefCell<Vec<ViewAreaEvent>>>, gpui_kit::Subscription) {
    let events = Rc::new(RefCell::new(Vec::new()));
    let captured = events.clone();
    let sub = cx.update(|_, app| {
        app.subscribe(area, move |_, event: &ViewAreaEvent, _| {
            captured.borrow_mut().push(*event);
        })
    });
    (events, sub)
}

#[gpui_kit::test]
fn an_area_with_no_views_says_so(cx: &mut TestAppContext) {
    let (_area, cx) = open_area(cx);
    assert!(has_element(cx, "view-area-empty"));
    assert!(!has_element(cx, "view-area"));
}

#[gpui_kit::test]
fn every_open_view_gets_a_panel_and_the_last_one_is_active(cx: &mut TestAppContext) {
    let (area, cx) = open_area(cx);
    update_area(cx, &area, |a, cx| {
        a.add_view(panel("Orbit"), cx);
        a.add_view(panel("Ground"), cx);
        a.add_view(panel("XY"), cx);
    });
    assert!(has_element(cx, "view-area"));
    assert!(!has_element(cx, "view-area-empty"));
    assert!(has_panel(cx, 0) && has_panel(cx, 1) && has_panel(cx, 2));
    assert_eq!(count(cx, &area), 3);
    assert_eq!(active(cx, &area), Some(2));
}

#[gpui_kit::test]
fn maximise_shows_one_view_and_restore_brings_the_others_back(cx: &mut TestAppContext) {
    let (area, cx) = open_area(cx);
    update_area(cx, &area, |a, cx| {
        a.add_view(panel("Orbit"), cx);
        a.add_view(panel("Ground"), cx);
    });
    update_area(cx, &area, |a, cx| assert!(a.maximise(0, cx)));
    assert_eq!(mode(cx, &area), LayoutMode::Single);
    assert!(has_panel(cx, 0));
    assert!(!has_panel(cx, 1));

    update_area(cx, &area, |a, cx| a.restore(cx));
    assert_eq!(mode(cx, &area), LayoutMode::Tiled);
    assert!(has_panel(cx, 0) && has_panel(cx, 1));
}

#[gpui_kit::test]
fn enter_on_maximise_toggles_between_maximised_and_tiled(cx: &mut TestAppContext) {
    let (area, cx) = open_area(cx);
    update_area(cx, &area, |a, cx| {
        a.add_view(panel("Orbit"), cx);
        a.add_view(panel("Ground"), cx);
    });
    focus_control(cx, &area, 0, PanelControl::Maximise);
    press(cx, "enter");
    assert_eq!(mode(cx, &area), LayoutMode::Single);
    assert!(!has_panel(cx, 1));

    press(cx, "enter");
    assert_eq!(mode(cx, &area), LayoutMode::Tiled);
    assert!(has_panel(cx, 1));
}

/// Space, like Enter, toggles Maximise once and then Restore once.
#[gpui_kit::test]
fn space_on_maximise_toggles_once_each_way(cx: &mut TestAppContext) {
    let (area, cx) = open_area(cx);
    update_area(cx, &area, |a, cx| {
        a.add_view(panel("Orbit"), cx);
        a.add_view(panel("Ground"), cx);
    });
    focus_control(cx, &area, 0, PanelControl::Maximise);
    press(cx, "space");
    assert_eq!(mode(cx, &area), LayoutMode::Single);
    assert!(!has_panel(cx, 1));

    press(cx, "space");
    assert_eq!(mode(cx, &area), LayoutMode::Tiled);
    assert!(has_panel(cx, 1));
}

/// Space on Close emits one event, the same as a click.
#[gpui_kit::test]
fn space_on_close_emits_one_event(cx: &mut TestAppContext) {
    let (area, cx) = open_area(cx);
    update_area(cx, &area, |a, cx| {
        a.add_view(panel("Orbit"), cx);
    });
    let (events, _sub) = subscribe_events(cx, &area);
    focus_control(cx, &area, 0, PanelControl::Close);
    press(cx, "space");
    assert_eq!(*events.borrow(), vec![ViewAreaEvent::Close(0)]);
    assert_eq!(count(cx, &area), 1);
}

/// Enter on Maximise emits no close event and changes the mode once.
#[gpui_kit::test]
fn enter_on_maximise_emits_no_close_event(cx: &mut TestAppContext) {
    let (area, cx) = open_area(cx);
    update_area(cx, &area, |a, cx| {
        a.add_view(panel("Orbit"), cx);
        a.add_view(panel("Ground"), cx);
    });
    let (events, _sub) = subscribe_events(cx, &area);
    focus_control(cx, &area, 1, PanelControl::Maximise);
    press(cx, "enter");
    assert!(events.borrow().is_empty());
    assert_eq!(mode(cx, &area), LayoutMode::Single);
    assert_eq!(active(cx, &area), Some(1));
}

#[gpui_kit::test]
fn enter_on_close_emits_an_event_and_the_view_stays_until_the_caller_removes_it(
    cx: &mut TestAppContext,
) {
    let (area, cx) = open_area(cx);
    update_area(cx, &area, |a, cx| {
        a.add_view(panel("Orbit"), cx);
        a.add_view(panel("Ground"), cx);
    });
    let (events, _sub) = subscribe_events(cx, &area);
    focus_control(cx, &area, 0, PanelControl::Close);
    press(cx, "enter");

    assert_eq!(*events.borrow(), vec![ViewAreaEvent::Close(0)]);
    assert_eq!(count(cx, &area), 2);
    assert!(has_panel(cx, 0) && has_panel(cx, 1));

    update_area(cx, &area, |a, cx| assert!(a.remove_view(0, cx)));
    assert_eq!(count(cx, &area), 1);
    assert!(has_panel(cx, 0));
    assert!(!has_panel(cx, 1));
}

#[gpui_kit::test]
fn removing_the_active_view_leaves_another_one_active(cx: &mut TestAppContext) {
    let (area, cx) = open_area(cx);
    update_area(cx, &area, |a, cx| {
        a.add_view(panel("Orbit"), cx);
        a.add_view(panel("Ground"), cx);
    });
    assert_eq!(active(cx, &area), Some(1));
    update_area(cx, &area, |a, cx| assert!(a.remove_view(1, cx)));
    assert_eq!(active(cx, &area), Some(0));
}

#[gpui_kit::test]
fn tab_moves_through_each_title_bar_button_in_order(cx: &mut TestAppContext) {
    let (area, cx) = open_area(cx);
    update_area(cx, &area, |a, cx| {
        a.add_view(panel("Orbit"), cx);
        a.add_view(panel("Ground"), cx);
    });
    focus_control(cx, &area, 0, PanelControl::Maximise);
    let first = focused_id(cx);

    cx.simulate_keystrokes("tab");
    settle(cx);
    let second = focused_id(cx);

    cx.simulate_keystrokes("tab");
    settle(cx);
    let third = focused_id(cx);

    assert!(first.is_some() && second.is_some() && third.is_some());
    assert_ne!(first, second, "Tab moves from Maximise to Close");
    assert_ne!(second, third, "Tab moves from Close to the next view");

    cx.simulate_keystrokes("shift-tab");
    settle(cx);
    assert_eq!(focused_id(cx), second, "Shift+Tab moves back to Close");
}

#[gpui_kit::test]
fn closing_every_view_returns_to_the_empty_state(cx: &mut TestAppContext) {
    let (area, cx) = open_area(cx);
    update_area(cx, &area, |a, cx| {
        a.add_view(panel("Orbit"), cx);
    });
    assert!(has_panel(cx, 0));
    update_area(cx, &area, |a, cx| assert!(a.remove_view(0, cx)));
    assert!(has_element(cx, "view-area-empty"));
    assert!(!has_element(cx, "view-area"));
}
