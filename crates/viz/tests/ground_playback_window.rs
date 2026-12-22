//! Window tests for playback on the ground track: the keys, the timer, the end of
//! playback, and rows that arrive while it plays.

use std::time::Duration;

use gpui_kit::{
    AppContext as _, Entity, FocusHandle, TestAppContext, VisualTestContext, base::Root, px, size,
    test::TestWindowExt as _,
};
use viz::{GroundMode, GroundPoint, GroundTrackView};

fn objects() -> Vec<String> {
    vec!["Sat".to_owned()]
}

/// Thirty epochs, "t0" to "t29", on one object.
fn points(from: usize, to: usize) -> Vec<GroundPoint> {
    (from..to)
        .map(|i| GroundPoint {
            object: "Sat".to_owned(),
            epoch: format!("t{i}"),
            latitude_deg: 0.0,
            longitude_deg: -90.0 + i as f64 * 0.5,
        })
        .collect()
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

/// A ground track with 30 points open, and its map button focused, ready for keys.
fn open_track(cx: &mut TestAppContext) -> (Entity<GroundTrackView>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        cx.set_reduce_motion(true);
    });
    let mut view: Option<Entity<GroundTrackView>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let entity = cx.new(GroundTrackView::new);
        view = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    visual_cx.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual_cx);
    let view = view.expect("view created");
    let names = objects();
    update_view(visual_cx, &view, |v, cx| v.open("Track", &names, cx));
    update_view(visual_cx, &view, |v, cx| v.append(points(0, 30), cx));
    visual_cx.update(|window, app| {
        view.update(app, |v, cx| {
            v.focus_mode_button(GroundMode::Map, window, cx)
        });
    });
    settle(visual_cx);
    (view, visual_cx)
}

fn update_view(
    cx: &mut VisualTestContext,
    view: &Entity<GroundTrackView>,
    change: impl FnOnce(&mut GroundTrackView, &mut gpui_kit::Context<GroundTrackView>),
) {
    cx.update(|_, app| view.update(app, change));
    settle(cx);
}

fn cursor(cx: &mut VisualTestContext, view: &Entity<GroundTrackView>) -> Option<f64> {
    cx.update(|_, app| view.read(app).playback().cursor())
}

fn is_playing(cx: &mut VisualTestContext, view: &Entity<GroundTrackView>) -> bool {
    cx.update(|_, app| view.read(app).playback().is_playing())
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

#[gpui_kit::test]
fn p_plays_and_pauses_and_s_stops(cx: &mut TestAppContext) {
    let (view, cx) = open_track(cx);
    press(cx, "p");
    assert!(is_playing(cx, &view));
    assert_eq!(cursor(cx, &view), Some(0.0));
    press(cx, "p");
    assert!(!is_playing(cx, &view));
    press(cx, "p");
    wait(cx, 300);
    press(cx, "s");
    assert_eq!(cursor(cx, &view), None);
    assert!(!is_playing(cx, &view));
}

#[gpui_kit::test]
fn the_timer_moves_the_cursor_only_while_playing(cx: &mut TestAppContext) {
    let (view, cx) = open_track(cx);
    press(cx, "p");
    wait(cx, 500);
    let moving = cursor(cx, &view).expect("cursor");
    assert!(moving > 0.0, "the timer moved the cursor to {moving}");
    press(cx, "p");
    wait(cx, 500);
    assert_eq!(cursor(cx, &view), Some(moving), "no movement while paused");
}

#[gpui_kit::test]
fn playback_stops_at_the_last_epoch(cx: &mut TestAppContext) {
    let (view, cx) = open_track(cx);
    press(cx, "p");
    wait(cx, 60_000);
    assert_eq!(cursor(cx, &view), Some(29.0));
    assert!(!is_playing(cx, &view));
}

#[gpui_kit::test]
fn new_rows_do_not_move_the_playback_position(cx: &mut TestAppContext) {
    let (view, cx) = open_track(cx);
    press(cx, "p");
    wait(cx, 500);
    let before = cursor(cx, &view);
    update_view(cx, &view, |v, cx| v.append(points(30, 60), cx));
    assert_eq!(cursor(cx, &view), before);
}

#[gpui_kit::test]
fn step_keys_move_one_epoch_and_pause(cx: &mut TestAppContext) {
    let (view, cx) = open_track(cx);
    press(cx, ".");
    assert_eq!(cursor(cx, &view), Some(0.0));
    press(cx, ".");
    assert_eq!(cursor(cx, &view), Some(1.0));
    press(cx, ",");
    assert_eq!(cursor(cx, &view), Some(0.0));
    assert!(!is_playing(cx, &view));
}

fn focused(cx: &mut VisualTestContext) -> Option<FocusHandle> {
    cx.update(|window, app| window.focused(app))
}

/// The map is a tab stop of its own, so focus can move onto it and the playback keys
/// still reach the view from there.
#[gpui_kit::test]
fn keys_work_while_the_map_has_focus(cx: &mut TestAppContext) {
    let (view, cx) = open_track(cx);
    let before = focused(cx);
    cx.update(|window, app| view.update(app, |v, cx| v.focus_map(window, cx)));
    settle(cx);
    let on_map = focused(cx);
    assert!(on_map.is_some());
    assert_ne!(before, on_map, "focus moved from the Map button to the map");
    press(cx, "p");
    assert!(is_playing(cx, &view), "p plays while the map has focus");
    press(cx, "s");
    assert!(!is_playing(cx, &view), "s stops while the map has focus");
}
