//! Window tests for `DynamicDataView`: each state, in-place updates, the warning and
//! critical words, Tab and the arrow keys, and the bound on the rows built per frame.
//!
//! The cell elements sit inside the scrolling list, where the test lookup cannot see
//! them. The cursor readout above the list carries the same words, so the tests check it.

use gpui_kit::{
    AppContext as _, ElementId, Entity, FocusHandle, TestAppContext, VisualTestContext, base::Root,
    px, size, test::TestWindowExt as _,
};
use viz::{CellUpdate, DynamicDataView, Limits, Status, UpdateError};

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn open_view(cx: &mut TestAppContext) -> (Entity<DynamicDataView>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        cx.set_reduce_motion(true);
    });
    let mut view: Option<Entity<DynamicDataView>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let entity = cx.new(DynamicDataView::new);
        view = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    visual_cx.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual_cx);
    (view.expect("view created"), visual_cx)
}

/// Runs `change` on the view, then lets the window draw the result.
fn update_view<R>(
    cx: &mut VisualTestContext,
    view: &Entity<DynamicDataView>,
    change: impl FnOnce(&mut DynamicDataView, &mut gpui_kit::Context<DynamicDataView>) -> R,
) -> R {
    let result = cx.update(|_, app| view.update(app, change));
    settle(cx);
    result
}

fn has_element(cx: &mut VisualTestContext, name: &'static str) -> bool {
    cx.update(|window, _| window.try_find(ElementId::Name(name.into())).is_some())
}

fn focused(cx: &mut VisualTestContext) -> Option<FocusHandle> {
    cx.update(|window, app| window.focused(app))
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn cursor(cx: &mut VisualTestContext, view: &Entity<DynamicDataView>) -> (usize, usize) {
    cx.update(|_, app| view.read(app).cursor())
}

fn value(label: &str, value: f64) -> CellUpdate {
    CellUpdate {
        label: label.to_owned(),
        value: value.to_string(),
        reading: Some(value),
    }
}

fn limits(warn: f64, crit: f64) -> Limits {
    Limits {
        warn_low: -warn,
        warn_high: warn,
        crit_low: -crit,
        crit_high: crit,
    }
}

#[gpui_kit::test]
fn empty_state_asks_for_a_mission_run(cx: &mut TestAppContext) {
    let (_view, cx) = open_view(cx);
    assert!(has_element(cx, "dynamic-data-empty"));
    assert!(!has_element(cx, "dynamic-data-grid"));
}

#[gpui_kit::test]
fn error_state_replaces_the_grid(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open("Display1", 0, 3, cx));
    assert!(has_element(cx, "dynamic-data-error"));
    assert!(!has_element(cx, "dynamic-data-grid"));
}

#[gpui_kit::test]
fn streaming_state_shows_the_grid_before_the_end(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open("Display1", 2, 2, cx));
    update_view(cx, &view, |v, cx| {
        v.update_cell(0, 0, value("Sma", 7000.0), cx)
    })
    .expect("in range");
    assert!(has_element(cx, "dynamic-data-grid"));
    let status = cx.update(|_, app| view.read(app).state().status());
    assert_eq!(status, Status::Streaming);
}

#[gpui_kit::test]
fn filled_state_keeps_the_grid_after_the_end(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open("Display1", 2, 2, cx));
    update_view(cx, &view, |v, cx| v.end(cx));
    assert!(has_element(cx, "dynamic-data-grid"));
    let status = cx.update(|_, app| view.read(app).state().status());
    assert_eq!(status, Status::Filled);
}

#[gpui_kit::test]
fn an_update_changes_only_its_own_cell(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open("Display1", 2, 2, cx));
    update_view(cx, &view, |v, cx| {
        v.update_cell(1, 0, value("Ecc", 0.5), cx)
    })
    .expect("in range");
    let (changed, other) = cx.update(|_, app| {
        let state = view.read(app).state();
        let grid = state.grid().expect("grid");
        (
            grid.cell(1, 0).map(|c| c.value.clone()),
            grid.cell(0, 1).map(|c| c.value.clone()),
        )
    });
    assert_eq!(changed.as_deref(), Some("0.5"));
    assert_eq!(other.as_deref(), Some(""));
}

#[gpui_kit::test]
fn an_update_outside_the_grid_is_refused(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open("Display1", 2, 2, cx));
    let result = update_view(cx, &view, |v, cx| {
        v.update_cell(2, 0, value("Ecc", 0.5), cx)
    });
    assert!(matches!(result, Err(UpdateError::OutOfRange(_))));
    let status = cx.update(|_, app| view.read(app).state().status());
    assert_eq!(
        status,
        Status::Streaming,
        "a refused update changes no state"
    );
}

#[gpui_kit::test]
fn tab_reaches_the_grid_and_the_arrows_move_the_cursor(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open("Display1", 3, 3, cx));
    assert_eq!(focused(cx), None, "nothing has focus before Tab");

    press(cx, "tab");
    assert!(focused(cx).is_some(), "Tab reaches the grid");
    assert!(
        has_element(cx, "dynamic-data-readout"),
        "the cursor readout is shown"
    );
    assert_eq!(cursor(cx, &view), (0, 0));

    press(cx, "right");
    assert_eq!(cursor(cx, &view), (0, 1));
    press(cx, "down");
    assert_eq!(cursor(cx, &view), (1, 1));
    press(cx, "left");
    press(cx, "up");
    assert_eq!(cursor(cx, &view), (0, 0));
}

#[gpui_kit::test]
fn the_cursor_stops_at_the_edges(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open("Display1", 2, 2, cx));
    press(cx, "tab");
    press(cx, "left");
    press(cx, "up");
    assert_eq!(cursor(cx, &view), (0, 0));
    press(cx, "right");
    press(cx, "right");
    press(cx, "down");
    press(cx, "down");
    assert_eq!(cursor(cx, &view), (1, 1));
}

#[gpui_kit::test]
fn warning_and_critical_cells_show_a_word_as_well_as_a_colour(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open("Display1", 1, 2, cx));
    update_view(cx, &view, |v, cx| v.set_limits(0, 0, limits(1.0, 2.0), cx)).expect("in range");
    update_view(cx, &view, |v, cx| v.set_limits(0, 1, limits(1.0, 2.0), cx)).expect("in range");
    press(cx, "tab");

    // Cell (0, 0) inside its limits: no word.
    update_view(cx, &view, |v, cx| v.update_cell(0, 0, value("A", 0.5), cx)).expect("in range");
    assert!(!has_element(cx, "dynamic-data-level"));

    // Cell (0, 0) past its warning limit: the word is shown in the readout.
    update_view(cx, &view, |v, cx| v.update_cell(0, 0, value("A", 1.5), cx)).expect("in range");
    assert!(has_element(cx, "dynamic-data-level"));

    // Cell (0, 1) past its critical limit: the cursor moves there and its word is shown.
    update_view(cx, &view, |v, cx| v.update_cell(0, 1, value("B", 2.5), cx)).expect("in range");
    press(cx, "right");
    assert_eq!(cursor(cx, &view), (0, 1));
    assert!(has_element(cx, "dynamic-data-level"));

    // Back on a normal cell: no word.
    update_view(cx, &view, |v, cx| v.update_cell(0, 0, value("A", 0.5), cx)).expect("in range");
    press(cx, "left");
    assert_eq!(cursor(cx, &view), (0, 0));
    assert!(!has_element(cx, "dynamic-data-level"));
}

#[gpui_kit::test]
fn a_thousand_cell_grid_builds_only_the_rows_on_screen(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| {
        v.open("Big", 100, 10, cx);
        for row in 0..100 {
            for col in 0..10 {
                v.update_cell(row, col, value("x", (row * 10 + col) as f64), cx)
                    .expect("in range");
            }
        }
    });
    let built = cx.update(|_, app| view.read(app).rows_built());
    assert!(built > 0, "some rows are drawn");
    assert!(built < 50, "{built} of 100 rows were built in one frame");
}
