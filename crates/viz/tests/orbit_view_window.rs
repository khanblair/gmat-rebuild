//! Window tests for `OrbitPlotView`: each state, the mode switch, Tab order,
//! the table keys and the camera keys.

use std::time::Duration;

use engine_protocol::{OrbitPoint, PlotEndFrame, PlotKind, PlotOpenFrame, PlotPointsFrame};
use gpui_kit::{
    AppContext as _, Entity, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollEvent,
    ScrollSource, TestAppContext, TouchPhase, VisualTestContext, base::Root, point, px, size,
    test::TestWindowExt as _,
};
use viz::{EARTH_RADIUS_KM, OrbitMode, OrbitPlotView};

fn open_frame() -> PlotOpenFrame {
    PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "Orbit".to_owned(),
        kind: PlotKind::OrbitView,
        curves: Vec::new(),
        objects: vec!["Sat".to_owned()],
        x_axis: String::new(),
        y_axis: String::new(),
    }
}

fn points(from: usize, to: usize) -> PlotPointsFrame {
    PlotPointsFrame::OrbitView {
        name: "Orbit".to_owned(),
        points: (from..to)
            .map(|i| {
                let angle = i as f64 * 0.05;
                OrbitPoint {
                    epoch: i as f64,
                    object: "Sat".to_owned(),
                    position: [7000.0 * angle.cos(), 7000.0 * angle.sin(), 0.0],
                    velocity: [0.0; 3],
                    reference: None,
                }
            })
            .collect(),
    }
}

fn end_frame(dropped_points: u64) -> PlotEndFrame {
    PlotEndFrame {
        dropped_satellites: 0,
        dropped_cells: 0,
        name: "Orbit".to_owned(),
        kind: PlotKind::OrbitView,
        dropped_points,
    }
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn open_view(cx: &mut TestAppContext) -> (Entity<OrbitPlotView>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        cx.set_reduce_motion(true);
    });
    let mut view: Option<Entity<OrbitPlotView>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let entity = cx.new(OrbitPlotView::new);
        view = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    visual_cx.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual_cx);
    (view.expect("view created"), visual_cx)
}

fn update_view(
    cx: &mut VisualTestContext,
    view: &Entity<OrbitPlotView>,
    change: impl FnOnce(&mut OrbitPlotView, &mut gpui_kit::Context<OrbitPlotView>),
) {
    cx.update(|_, app| view.update(app, change));
    settle(cx);
}

fn has_element(cx: &mut VisualTestContext, id: &'static str) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

fn focus_mode(cx: &mut VisualTestContext, view: &Entity<OrbitPlotView>, mode: OrbitMode) {
    cx.update(|window, app| {
        view.update(app, |v, cx| v.focus_mode_button(mode, window, cx));
    });
    settle(cx);
}

fn focused_id(cx: &mut VisualTestContext) -> Option<gpui_kit::FocusHandle> {
    cx.update(|window, app| window.focused(app))
}

#[gpui_kit::test]
fn empty_state_asks_for_a_mission_run(cx: &mut TestAppContext) {
    let (_view, cx) = open_view(cx);
    assert!(has_element(cx, "orbit-plot-empty"));
    assert!(!has_element(cx, "orbit-plot"));
}

#[gpui_kit::test]
fn streaming_state_shows_the_orbit_before_the_end(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 50), cx));
    assert!(has_element(cx, "orbit-plot"));
    assert!(has_element(cx, "orbit-plot-canvas"));
    assert!(!has_element(cx, "orbit-plot-empty"));
    assert!(!has_element(cx, "orbit-plot-error"));
}

#[gpui_kit::test]
fn filled_state_keeps_the_orbit_after_the_end(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 500), cx));
    update_view(cx, &view, |v, cx| v.end(end_frame(3), cx));
    assert!(has_element(cx, "orbit-plot-canvas"));
    let dropped = cx.update(|_, app| {
        view.read(app)
            .state()
            .model()
            .map(|model| model.borrow().dropped())
    });
    assert_eq!(dropped, Some(3));
}

#[gpui_kit::test]
fn error_state_replaces_the_orbit(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.fail("Engine stopped.".to_owned(), cx));
    assert!(has_element(cx, "orbit-plot-error"));
    assert!(!has_element(cx, "orbit-plot"));
}

/// The view fits the data as it arrives: the radius is the largest sample, 7000 km here.
#[gpui_kit::test]
fn the_view_fits_all_the_data(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 30), cx));
    let camera = cx.update(|_, app| view.read(app).camera());
    assert!(
        (camera.extent - 7000.0).abs() < 1.0,
        "extent {}",
        camera.extent
    );
    assert_eq!(camera.zoom, 1.0);
}

#[gpui_kit::test]
fn body_radius_defaults_to_earth(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    let radius = cx.update(|_, app| view.read(app).body_radius());
    assert_eq!(radius, EARTH_RADIUS_KM);
}

/// Tab and Shift+Tab move between the 3D and Table buttons through the Root wrapper.
#[gpui_kit::test]
fn tab_and_shift_tab_move_between_the_mode_buttons(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 30), cx));
    focus_mode(cx, &view, OrbitMode::Orbit);
    let orbit = focused_id(cx);

    cx.simulate_keystrokes("tab");
    settle(cx);
    let table = focused_id(cx);
    assert!(orbit.is_some() && table.is_some());
    assert_ne!(
        orbit, table,
        "Tab moves from the 3D view button to the Table button"
    );

    cx.simulate_keystrokes("shift-tab");
    settle(cx);
    assert_eq!(
        focused_id(cx),
        orbit,
        "Shift+Tab moves back to the 3D view button"
    );
}

/// Enter on the focused Table button switches to the table.
#[gpui_kit::test]
fn enter_on_the_table_button_switches_to_the_table(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 30), cx));
    assert!(has_element(cx, "orbit-plot-canvas"));

    focus_mode(cx, &view, OrbitMode::Table);
    cx.update(|window, app| window.press("enter", app));
    settle(cx);

    let mode = cx.update(|_, app| view.read(app).mode());
    assert_eq!(mode, OrbitMode::Table);
    assert!(has_element(cx, "orbit-plot-table"));
    assert!(!has_element(cx, "orbit-plot-canvas"));
}

/// Arrow, Page, Home and End keys move the table cursor when the table has focus.
#[gpui_kit::test]
fn table_keys_move_the_row_cursor(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 100), cx));
    focus_mode(cx, &view, OrbitMode::Table);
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

/// Arrow keys turn the view, Shift with an arrow pans it, + zooms, and 0 resets.
#[gpui_kit::test]
fn camera_keys_turn_pan_zoom_and_reset(cx: &mut TestAppContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 30), cx));
    cx.update(|window, app| {
        view.update(app, |v, cx| v.focus_orbit(window, cx));
    });
    settle(cx);

    let camera = |cx: &mut VisualTestContext| cx.update(|_, app| view.read(app).camera());
    let start = camera(cx);

    cx.simulate_keystrokes("left");
    settle(cx);
    assert!(camera(cx).yaw != start.yaw, "left arrow turns the view");

    cx.simulate_keystrokes("shift-right");
    settle(cx);
    assert!(camera(cx).pan[0] > 0.0, "Shift+right pans the view");

    cx.simulate_keystrokes("=");
    settle(cx);
    assert!(camera(cx).zoom > start.zoom, "= zooms in");

    cx.simulate_keystrokes("0");
    settle(cx);
    let after = camera(cx);
    assert_eq!(after.zoom, 1.0);
    assert_eq!(after.pan, [0.0, 0.0]);
}

/// A view with 30 points open and the 3D canvas focused, ready for keys and the mouse.
fn open_orbit(cx: &mut TestAppContext) -> (Entity<OrbitPlotView>, &mut VisualTestContext) {
    let (view, cx) = open_view(cx);
    update_view(cx, &view, |v, cx| v.open(open_frame(), cx));
    update_view(cx, &view, |v, cx| v.append(points(0, 30), cx));
    cx.update(|window, app| view.update(app, |v, cx| v.focus_orbit(window, cx)));
    settle(cx);
    (view, cx)
}

fn cursor(cx: &mut VisualTestContext, view: &Entity<OrbitPlotView>) -> Option<f64> {
    cx.update(|_, app| view.read(app).playback().cursor())
}

fn is_playing(cx: &mut VisualTestContext, view: &Entity<OrbitPlotView>) -> bool {
    cx.update(|_, app| view.read(app).playback().is_playing())
}

fn camera_of(
    cx: &mut VisualTestContext,
    view: &Entity<OrbitPlotView>,
) -> viz::orbit_camera::OrbitCamera {
    cx.update(|_, app| view.read(app).camera())
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

/// Advances the test clock, so any timer that is due fires.
fn wait(cx: &mut VisualTestContext, millis: u64) {
    cx.executor().advance_clock(Duration::from_millis(millis));
    settle(cx);
}

/// The centre of the 3D canvas, in window pixels.
fn canvas_centre(cx: &mut VisualTestContext) -> Point<Pixels> {
    cx.update(|window, _| window.find("orbit-plot-canvas").bounds().center())
}

/// A mouse drag with one button, from `from` to `to`.
fn drag(cx: &mut VisualTestContext, button: MouseButton, from: Point<Pixels>, to: Point<Pixels>) {
    cx.simulate_mouse_down(from, button, Modifiers::default());
    cx.simulate_mouse_move(to, button, Modifiers::default());
    cx.simulate_mouse_up(to, button, Modifiers::default());
    settle(cx);
}

fn wheel(cx: &mut VisualTestContext, at: Point<Pixels>, dy: f32) {
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
        modifiers: Modifiers::default(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    settle(cx);
}

/// P plays and pauses, and S returns to the full track.
#[gpui_kit::test]
fn p_plays_and_pauses_and_s_stops(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    press(cx, "p");
    assert!(is_playing(cx, &view));
    assert_eq!(
        cursor(cx, &view),
        Some(0.0),
        "play starts at the first epoch"
    );
    press(cx, "p");
    assert!(!is_playing(cx, &view));
    assert_eq!(cursor(cx, &view), Some(0.0), "pause keeps the position");
    press(cx, "p");
    wait(cx, 300);
    press(cx, "s");
    assert_eq!(cursor(cx, &view), None, "stop returns to the full track");
    assert!(!is_playing(cx, &view));
}

/// The cursor moves on the timer while playing, and stops moving when paused.
#[gpui_kit::test]
fn the_timer_moves_the_cursor_only_while_playing(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    press(cx, "p");
    wait(cx, 500);
    let moving = cursor(cx, &view).expect("cursor");
    assert!(moving > 0.0, "the timer moved the cursor to {moving}");
    press(cx, "p");
    wait(cx, 500);
    assert_eq!(cursor(cx, &view), Some(moving), "no movement while paused");
}

/// Playback stops at the last epoch, and the speed does not carry on past it.
#[gpui_kit::test]
fn playback_stops_at_the_last_epoch(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    press(cx, "p");
    wait(cx, 60_000);
    assert_eq!(cursor(cx, &view), Some(29.0));
    assert!(!is_playing(cx, &view));
}

/// Rows that arrive during playback do not move the position.
#[gpui_kit::test]
fn new_rows_do_not_move_the_playback_position(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    press(cx, "p");
    wait(cx, 500);
    let before = cursor(cx, &view);
    update_view(cx, &view, |v, cx| v.append(points(30, 60), cx));
    assert_eq!(cursor(cx, &view), before);
}

/// The step keys move one epoch and pause; the speed keys change the speed within limits.
#[gpui_kit::test]
fn step_and_speed_keys(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    press(cx, ".");
    assert_eq!(
        cursor(cx, &view),
        Some(0.0),
        "a forward step from the full track"
    );
    press(cx, ".");
    assert_eq!(cursor(cx, &view), Some(1.0));
    press(cx, ",");
    assert_eq!(cursor(cx, &view), Some(0.0));
    let speed = |cx: &mut VisualTestContext| cx.update(|_, app| view.read(app).playback().speed());
    assert_eq!(speed(cx), 1.0);
    press(cx, "]");
    assert_eq!(speed(cx), 2.0);
    press(cx, "[");
    press(cx, "[");
    assert_eq!(speed(cx), 0.5);
}

/// Dragging right with the left button turns the front of the scene to the right.
#[gpui_kit::test]
fn drag_with_the_left_button_rotates_the_view(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    let start = camera_of(cx, &view);
    let centre = canvas_centre(cx);
    drag(
        cx,
        MouseButton::Left,
        centre,
        Point {
            x: centre.x + px(40.0),
            y: centre.y,
        },
    );
    let after = camera_of(cx, &view);
    assert!(after.yaw > start.yaw, "yaw {} -> {}", start.yaw, after.yaw);
    assert_eq!(after.pan, start.pan, "a left drag does not pan");
}

/// Dragging down with the left button tilts the view: the pitch goes up.
#[gpui_kit::test]
fn drag_down_changes_the_pitch(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    let start = camera_of(cx, &view);
    let centre = canvas_centre(cx);
    drag(
        cx,
        MouseButton::Left,
        centre,
        Point {
            x: centre.x,
            y: centre.y + px(40.0),
        },
    );
    let after = camera_of(cx, &view);
    assert!(
        after.pitch > start.pitch,
        "pitch {} -> {}",
        start.pitch,
        after.pitch
    );
}

/// Dragging with the right button pans the scene and keeps the angles.
#[gpui_kit::test]
fn drag_with_the_right_button_pans_the_view(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    let start = camera_of(cx, &view);
    let centre = canvas_centre(cx);
    drag(
        cx,
        MouseButton::Right,
        centre,
        Point {
            x: centre.x + px(40.0),
            y: centre.y,
        },
    );
    let after = camera_of(cx, &view);
    assert!(after.pan[0] > 0.0, "pan {:?}", after.pan);
    assert_eq!(after.yaw, start.yaw, "a right drag does not turn the view");
}

/// The wheel zooms: scrolling up zooms in, scrolling down zooms out.
#[gpui_kit::test]
fn the_wheel_zooms_in_and_out(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    let centre = canvas_centre(cx);
    wheel(cx, centre, 20.0);
    let zoomed_in = camera_of(cx, &view).zoom;
    assert!(zoomed_in > 1.0, "zoom {zoomed_in} after scrolling up");
    wheel(cx, centre, -20.0);
    let zoomed_out = camera_of(cx, &view).zoom;
    assert!(
        zoomed_out < zoomed_in,
        "zoom {zoomed_out} after scrolling down"
    );
}
