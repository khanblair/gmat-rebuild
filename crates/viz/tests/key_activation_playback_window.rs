//! Window tests that Enter and Space on a playback button act once. gpui sends a click
//! to a focused element on Enter and Space, so a button that also has its own key
//! handler would act twice. Each test presses the key once and checks the state, so a
//! second action shows up as a wrong result (a toggle that did nothing, or a step of two).

use engine_protocol::{OrbitPoint, PlotKind, PlotOpenFrame, PlotPointsFrame};
use gpui_kit::{
    AppContext as _, Entity, TestAppContext, VisualTestContext, base::Root, px, size,
    test::TestWindowExt as _,
};
use viz::{GroundMode, GroundPoint, GroundTrackView, OrbitMode, OrbitPlotView};

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

/// Presses one key the way a user does: key down, then key up. `simulate_keystrokes`
/// sends only key down, which never gives gpui's keyboard click.
fn press(cx: &mut VisualTestContext, key: &str) {
    cx.update(|window, app| window.press(key, app));
    settle(cx);
}

/// Presses Tab `count` times.
fn tab(cx: &mut VisualTestContext, count: usize) {
    for _ in 0..count {
        press(cx, "tab");
    }
}

fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        cx.set_reduce_motion(true);
    });
}

// ---- Orbit view -----------------------------------------------------------

fn orbit_frame() -> PlotOpenFrame {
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

fn orbit_points() -> PlotPointsFrame {
    PlotPointsFrame::OrbitView {
        name: "Orbit".to_owned(),
        points: (0..30)
            .map(|i| OrbitPoint {
                epoch: i as f64,
                object: "Sat".to_owned(),
                position: [7000.0, i as f64, 0.0],
                velocity: [0.0; 3],
                reference: None,
            })
            .collect(),
    }
}

/// An orbit view with 30 points, replaying and paused at the first epoch, and its Data
/// table button focused. Tab order from there, into the playback row: Play, Stop,
/// Step back, Step forward, Slower, Faster, position.
fn open_orbit(cx: &mut TestAppContext) -> (Entity<OrbitPlotView>, &mut VisualTestContext) {
    init(cx);
    let mut view: Option<Entity<OrbitPlotView>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let entity = cx.new(OrbitPlotView::new);
        view = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    visual_cx.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual_cx);
    let view = view.expect("view created");
    visual_cx.update(|_, app| view.update(app, |v, cx| v.open(orbit_frame(), cx)));
    settle(visual_cx);
    visual_cx.update(|_, app| view.update(app, |v, cx| v.append(orbit_points(), cx)));
    settle(visual_cx);
    visual_cx.update(|window, app| {
        view.update(app, |v, cx| {
            v.focus_mode_button(OrbitMode::Table, window, cx)
        })
    });
    settle(visual_cx);
    // The playback row shows once the cursor is set: step to the first epoch.
    press(visual_cx, ".");
    (view, visual_cx)
}

#[gpui_kit::test]
fn orbit_play_enter_starts_and_then_pauses_once_each(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    tab(cx, 1);
    press(cx, "enter");
    assert!(cx.update(|_, app| view.read(app).playback().is_playing()));
    press(cx, "enter");
    assert!(!cx.update(|_, app| view.read(app).playback().is_playing()));
}

#[gpui_kit::test]
fn orbit_play_space_starts_and_then_pauses_once_each(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    tab(cx, 1);
    press(cx, "space");
    assert!(cx.update(|_, app| view.read(app).playback().is_playing()));
    press(cx, "space");
    assert!(!cx.update(|_, app| view.read(app).playback().is_playing()));
}

/// Step forward from the first epoch moves to the second, once.
#[gpui_kit::test]
fn orbit_step_forward_enter_moves_one_epoch(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    tab(cx, 4);
    press(cx, "enter");
    let cursor = cx.update(|_, app| view.read(app).playback().cursor());
    assert_eq!(cursor, Some(1.0), "one Enter steps one epoch");
}

#[gpui_kit::test]
fn orbit_step_forward_space_moves_one_epoch(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    tab(cx, 4);
    press(cx, "space");
    let cursor = cx.update(|_, app| view.read(app).playback().cursor());
    assert_eq!(cursor, Some(1.0), "one Space steps one epoch");
}

/// Faster doubles the speed once per press.
#[gpui_kit::test]
fn orbit_faster_enter_doubles_the_speed_once(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    let before = cx.update(|_, app| view.read(app).playback().speed());
    tab(cx, 6);
    press(cx, "enter");
    let after = cx.update(|_, app| view.read(app).playback().speed());
    assert_eq!(after, before * 2.0, "one Enter moves one speed step");
}

#[gpui_kit::test]
fn orbit_slower_space_halves_the_speed_once(cx: &mut TestAppContext) {
    let (view, cx) = open_orbit(cx);
    let before = cx.update(|_, app| view.read(app).playback().speed());
    tab(cx, 5);
    press(cx, "space");
    let after = cx.update(|_, app| view.read(app).playback().speed());
    assert_eq!(after, before / 2.0, "one Space moves one speed step");
}

// ---- Ground track ---------------------------------------------------------

fn ground_points(from: usize, to: usize) -> Vec<GroundPoint> {
    (from..to)
        .map(|i| GroundPoint {
            object: "Sat".to_owned(),
            epoch: format!("t{i}"),
            latitude_deg: 0.0,
            longitude_deg: -90.0 + i as f64 * 0.5,
        })
        .collect()
}

/// A ground track with 30 points, replaying and paused at the first epoch, and its Data
/// table button focused. Tab order from there, into the playback row: Play, Stop,
/// Step back, Step forward, Slower, Faster, position.
fn open_ground(cx: &mut TestAppContext) -> (Entity<GroundTrackView>, &mut VisualTestContext) {
    init(cx);
    let mut view: Option<Entity<GroundTrackView>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let entity = cx.new(GroundTrackView::new);
        view = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    visual_cx.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual_cx);
    let view = view.expect("view created");
    let names = vec!["Sat".to_owned()];
    visual_cx.update(|_, app| view.update(app, |v, cx| v.open("Track", &names, cx)));
    settle(visual_cx);
    visual_cx.update(|_, app| view.update(app, |v, cx| v.append(ground_points(0, 30), cx)));
    settle(visual_cx);
    visual_cx.update(|window, app| {
        view.update(app, |v, cx| {
            v.focus_mode_button(GroundMode::Table, window, cx)
        })
    });
    settle(visual_cx);
    press(visual_cx, ".");
    (view, visual_cx)
}

#[gpui_kit::test]
fn ground_play_enter_starts_and_then_pauses_once_each(cx: &mut TestAppContext) {
    let (view, cx) = open_ground(cx);
    tab(cx, 1);
    press(cx, "enter");
    assert!(cx.update(|_, app| view.read(app).playback().is_playing()));
    press(cx, "enter");
    assert!(!cx.update(|_, app| view.read(app).playback().is_playing()));
}

#[gpui_kit::test]
fn ground_play_space_starts_and_then_pauses_once_each(cx: &mut TestAppContext) {
    let (view, cx) = open_ground(cx);
    tab(cx, 1);
    press(cx, "space");
    assert!(cx.update(|_, app| view.read(app).playback().is_playing()));
    press(cx, "space");
    assert!(!cx.update(|_, app| view.read(app).playback().is_playing()));
}

#[gpui_kit::test]
fn ground_step_forward_enter_moves_one_epoch(cx: &mut TestAppContext) {
    let (view, cx) = open_ground(cx);
    tab(cx, 4);
    press(cx, "enter");
    let cursor = cx.update(|_, app| view.read(app).playback().cursor());
    assert_eq!(cursor, Some(1.0), "one Enter steps one epoch");
}
