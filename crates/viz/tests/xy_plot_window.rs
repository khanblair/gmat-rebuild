//! Window tests for `XyPlotView`: each state, and the keyboard switch to the table.

use engine_protocol::{PlotEndFrame, PlotKind, PlotOpenFrame, PlotPointsFrame, XyPoint};
use gpui_kit::{
    AppContext as _, Entity, TestAppContext, VisualTestContext, base::Root, px, size,
    test::TestWindowExt as _,
};
use viz::{ViewMode, XyPlotView};

fn open_frame() -> PlotOpenFrame {
    PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "Orbit altitude".to_owned(),
        kind: PlotKind::Xy,
        curves: vec!["Sat1".to_owned(), "Sat2".to_owned()],
        objects: Vec::new(),
        x_axis: "Time".to_owned(),
        y_axis: "Altitude".to_owned(),
    }
}

fn points(from: usize, to: usize) -> PlotPointsFrame {
    PlotPointsFrame::Xy {
        name: "Orbit altitude".to_owned(),
        points: (from..to)
            .map(|i| XyPoint {
                x: i as f64,
                y: vec![i as f64 * 2.0, (i as f64).sqrt()],
            })
            .collect(),
    }
}

fn end_frame(dropped_points: u64) -> PlotEndFrame {
    PlotEndFrame {
        dropped_satellites: 0,
        dropped_cells: 0,
        name: "Orbit altitude".to_owned(),
        kind: PlotKind::Xy,
        dropped_points,
    }
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn open_view(cx: &mut TestAppContext) -> (Entity<XyPlotView>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        cx.set_reduce_motion(true);
    });
    let mut view: Option<Entity<XyPlotView>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let entity = cx.new(XyPlotView::new);
        view = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    visual_cx.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual_cx);
    (view.expect("view created"), visual_cx)
}

fn update_view(
    cx: &mut VisualTestContext,
    view: &Entity<XyPlotView>,
    change: impl FnOnce(&mut XyPlotView, &mut gpui_kit::Context<XyPlotView>),
) {
    cx.update(|_, app| view.update(app, change));
    settle(cx);
}

fn has_element(cx: &mut VisualTestContext, id: &'static str) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

#[gpui_kit::test]
fn empty_state_asks_for_a_mission_run(cx: &mut TestAppContext) {
    let (_view, cx) = open_view(cx);
    assert!(has_element(cx, "xy-plot-empty"));
    assert!(!has_element(cx, "xy-plot"));
}

#[gpui_kit::test]
fn streaming_state_shows_the_plot_before_the_end(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 50), cx));
    assert!(has_element(cx, "xy-plot"));
    assert!(has_element(cx, "xy-plot-canvas"));
    assert!(!has_element(cx, "xy-plot-empty"));
    assert!(!has_element(cx, "xy-plot-error"));
}

#[gpui_kit::test]
fn filled_state_shows_the_plot_after_the_end(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 500), cx));
    update_view(cx, &view, |v, cx| v.end(end_frame(3), cx));
    assert!(has_element(cx, "xy-plot-canvas"));
    let dropped = cx.update(|_, app| {
        view.read(app)
            .state()
            .model()
            .map(|model| model.borrow().dropped())
    });
    assert_eq!(dropped, Some(3));
}

#[gpui_kit::test]
fn error_state_replaces_the_plot(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.fail("Engine stopped.".to_owned(), cx));
    assert!(has_element(cx, "xy-plot-error"));
    assert!(!has_element(cx, "xy-plot"));
}

fn focus_mode(cx: &mut VisualTestContext, view: &Entity<XyPlotView>, mode: ViewMode) {
    cx.update(|window, app| {
        view.update(app, |v, cx| v.focus_mode_button(mode, window, cx));
    });
    settle(cx);
}

fn focused_id(cx: &mut VisualTestContext) -> Option<gpui_kit::FocusHandle> {
    cx.update(|window, app| window.focused(app))
}

/// Tab and Shift+Tab move between the Data table button and the table, through the Root
/// wrapper, the same way they do in the app window.
#[gpui_kit::test]
fn tab_and_shift_tab_move_between_the_mode_button_and_the_table(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 30), cx));
    focus_mode(cx, &view, ViewMode::Table);
    let button = focused_id(cx);
    cx.update(|window, app| window.press("enter", app));
    settle(cx);

    cx.simulate_keystrokes("tab");
    settle(cx);
    let table = focused_id(cx);
    assert!(button.is_some() && table.is_some());
    assert_ne!(button, table, "Tab moves from the button to the table");

    cx.simulate_keystrokes("shift-tab");
    settle(cx);
    assert_eq!(focused_id(cx), button, "Shift+Tab moves back to the button");

    // The same button leads back to the plot.
    cx.update(|window, app| window.press("enter", app));
    settle(cx);
    assert_eq!(cx.update(|_, app| view.read(app).mode()), ViewMode::Plot);
}

/// Enter on the focused Table button switches to the table.
#[gpui_kit::test]
fn enter_on_the_table_button_switches_to_the_table(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 30), cx));
    assert!(has_element(cx, "xy-plot-canvas"));

    focus_mode(cx, &view, ViewMode::Table);
    assert!(focused_id(cx).is_some(), "Table button has focus");
    cx.update(|window, app| window.press("enter", app));
    settle(cx);

    let mode = cx.update(|_, app| view.read(app).mode());
    assert_eq!(mode, ViewMode::Table);
    assert!(has_element(cx, "xy-plot-table"));
    assert!(!has_element(cx, "xy-plot-canvas"));
}

/// Arrow, Page, Home and End keys move the table cursor when the table has focus.
#[gpui_kit::test]
fn table_keys_move_the_row_cursor(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 100), cx));
    focus_mode(cx, &view, ViewMode::Table);
    cx.update(|window, app| window.press("enter", app));
    settle(cx);
    cx.update(|window, app| {
        view.update(app, |v, cx| v.focus_table(window, cx));
    });
    settle(cx);

    let row = |cx: &mut VisualTestContext| cx.update(|_, app| view.read(app).selected_row());
    assert_eq!(row(cx), 0);
    for (key, expected) in [
        ("down", 1),
        ("down", 2),
        ("up", 1),
        ("pagedown", 21),
        ("pageup", 1),
        ("end", 99),
        ("down", 99),
        ("home", 0),
        ("up", 0),
    ] {
        cx.simulate_keystrokes(key);
        settle(cx);
        assert_eq!(row(cx), expected, "after {key}");
    }
}

#[gpui_kit::test]
fn dropped_point_count_is_shown_in_the_status_line(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 30), cx));
    update_view(cx, &view, |v, cx| v.end(end_frame(4), cx));
    let line = cx.update(|_, app| view.read(app).state().status_line());
    assert_eq!(line, "30 points, 4 points dropped");
}

#[gpui_kit::test]
fn keyboard_moves_from_the_plot_to_the_table(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 30), cx));
    assert!(has_element(cx, "xy-plot-canvas"));

    // Focus the Table button, then press Enter on it.
    cx.update(|window, app| {
        view.update(app, |v, cx| {
            v.focus_mode_button(ViewMode::Table, window, cx)
        });
    });
    settle(cx);
    assert!(
        cx.update(|window, app| window.focused(app)).is_some(),
        "Table button has focus"
    );
    cx.update(|window, app| window.press("enter", app));
    settle(cx);

    let mode = cx.update(|_, app| view.read(app).mode());
    assert_eq!(mode, ViewMode::Table);
    assert!(has_element(cx, "xy-plot-table"));
    assert!(!has_element(cx, "xy-plot-canvas"));
}
