use engine_protocol::{OrbitPoint, PlotKind, PlotOpenFrame};

use super::*;
use crate::ground_model::{GroundPoint, GroundTrackModel};
use crate::ground_scene;
use crate::orbit_camera::OrbitCamera;
use crate::orbit_model::OrbitPlotModel;
use crate::orbit_scene;

/// Five epochs, 0 to 4.
fn timeline() -> Vec<f64> {
    vec![0.0, 1.0, 2.0, 3.0, 4.0]
}

#[test]
fn a_new_playback_shows_the_full_track_and_is_paused_at_1x() {
    let playback = Playback::default();
    assert_eq!(playback.cursor(), None);
    assert!(!playback.is_playing());
    assert_eq!(playback.speed(), 1.0);
    assert_eq!(playback.speed_text(), "1x");
}

#[test]
fn play_starts_at_the_first_epoch_and_a_tick_moves_one_step_at_1x() {
    let mut playback = Playback::default();
    playback.apply(PlaybackAction::PlayPause, &timeline());
    assert!(playback.is_playing());
    assert_eq!(playback.cursor(), Some(0.0));
    assert!(playback.tick(&timeline()));
    assert_eq!(playback.cursor(), Some(1.0));
}

#[test]
fn playing_stops_at_the_last_epoch_and_further_ticks_do_nothing() {
    let mut playback = Playback::default();
    playback.play(&timeline());
    let mut ticks = 0;
    while playback.tick(&timeline()) {
        ticks += 1;
        assert!(ticks < 100, "playback never stopped");
    }
    assert_eq!(playback.cursor(), Some(4.0));
    assert!(!playback.is_playing());
    assert!(!playback.tick(&timeline()));
    assert_eq!(playback.cursor(), Some(4.0));
}

#[test]
fn pause_keeps_the_cursor_and_play_resumes_from_it() {
    let mut playback = Playback::default();
    playback.play(&timeline());
    playback.tick(&timeline());
    playback.apply(PlaybackAction::PlayPause, &timeline());
    assert!(!playback.is_playing());
    assert_eq!(playback.cursor(), Some(1.0));
    playback.apply(PlaybackAction::PlayPause, &timeline());
    assert_eq!(playback.cursor(), Some(1.0));
    assert!(playback.is_playing());
}

#[test]
fn play_from_the_end_starts_again_at_the_first_epoch() {
    let mut playback = Playback::default();
    playback.seek(&timeline(), 1.0);
    playback.play(&timeline());
    assert_eq!(playback.cursor(), Some(0.0));
}

#[test]
fn stop_returns_to_the_full_track_and_keeps_the_speed() {
    let mut playback = Playback::default();
    playback.apply(PlaybackAction::Faster, &timeline());
    playback.play(&timeline());
    playback.tick(&timeline());
    playback.apply(PlaybackAction::Stop, &timeline());
    assert_eq!(playback.cursor(), None);
    assert!(!playback.is_playing());
    assert_eq!(playback.speed(), 2.0);
}

#[test]
fn a_step_moves_and_pauses_and_is_clamped_to_the_ends() {
    let mut playback = Playback::default();
    playback.play(&timeline());
    playback.step(&timeline(), 1);
    assert!(!playback.is_playing());
    assert_eq!(playback.cursor(), Some(1.0));
    playback.step(&timeline(), -5);
    assert_eq!(playback.cursor(), Some(0.0));
    playback.step(&timeline(), 10);
    assert_eq!(playback.cursor(), Some(4.0));
}

#[test]
fn a_step_from_the_full_track_goes_to_the_first_or_last_epoch() {
    let mut forward = Playback::default();
    forward.step(&timeline(), 1);
    assert_eq!(forward.cursor(), Some(0.0));
    let mut backward = Playback::default();
    backward.step(&timeline(), -1);
    assert_eq!(backward.cursor(), Some(4.0));
}

#[test]
fn speed_is_limited_to_a_quarter_and_eight_times() {
    let mut playback = Playback::default();
    for _ in 0..10 {
        playback.apply(PlaybackAction::Faster, &timeline());
    }
    assert_eq!(playback.speed(), 8.0);
    assert_eq!(playback.speed_text(), "8x");
    for _ in 0..10 {
        playback.apply(PlaybackAction::Slower, &timeline());
    }
    assert_eq!(playback.speed(), 0.25);
    assert_eq!(playback.speed_text(), "0.25x");
}

#[test]
fn a_quarter_speed_moves_one_step_every_four_ticks() {
    let mut playback = Playback::default();
    for _ in 0..2 {
        playback.apply(PlaybackAction::Slower, &timeline());
    }
    playback.play(&timeline());
    for _ in 0..3 {
        playback.tick(&timeline());
        assert_eq!(playback.cursor(), Some(0.0), "no step yet");
    }
    playback.tick(&timeline());
    assert_eq!(playback.cursor(), Some(1.0));
}

#[test]
fn a_faster_speed_moves_several_steps_in_one_tick() {
    let mut playback = Playback::default();
    for _ in 0..2 {
        playback.apply(PlaybackAction::Faster, &timeline());
    }
    playback.play(&timeline());
    playback.tick(&timeline());
    // 4x moves four steps in one tick: from epoch 0 to epoch 4, the last one.
    assert_eq!(playback.cursor(), Some(4.0));
    assert!(!playback.is_playing(), "and stops there");
}

#[test]
fn seek_moves_to_a_share_of_the_timeline_and_keeps_the_playing_state() {
    let mut playback = Playback::default();
    playback.seek(&timeline(), 0.5);
    assert_eq!(playback.cursor(), Some(2.0));
    assert!(!playback.is_playing());
    playback.play(&timeline());
    playback.seek(&timeline(), 0.0);
    assert_eq!(playback.cursor(), Some(0.0));
    assert!(playback.is_playing());
    playback.seek(&timeline(), 3.0);
    assert_eq!(playback.cursor(), Some(4.0));
    playback.seek(&timeline(), f64::NAN);
    assert_eq!(playback.cursor(), Some(0.0));
}

#[test]
fn an_empty_timeline_does_nothing() {
    let mut playback = Playback::default();
    playback.play(&[]);
    assert!(!playback.is_playing());
    assert_eq!(playback.cursor(), None);
    playback.step(&[], 1);
    playback.seek(&[], 0.5);
    assert_eq!(playback.cursor(), None);
}

#[test]
fn new_rows_do_not_move_the_cursor() {
    let mut playback = Playback::default();
    playback.seek(&timeline(), 0.5);
    assert_eq!(playback.cursor(), Some(2.0));
    // Epochs 5 to 8 arrive: the cursor still shows epoch 2.
    let grown = vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
    assert_eq!(playback.cursor(), Some(2.0));
    playback.step(&grown, 1);
    assert_eq!(playback.cursor(), Some(3.0), "a step goes on from epoch 2");
}

#[test]
fn a_shown_row_has_a_key_at_or_before_the_cursor() {
    assert!(shows(None, 99.0), "the full track shows every row");
    assert!(shows(Some(2.0), 2.0));
    assert!(shows(Some(2.0), 1.5));
    assert!(!shows(Some(2.0), 2.5));
    assert!(!shows(Some(2.0), f64::NAN));
}

#[test]
fn shortcut_keys_map_to_actions() {
    assert_eq!(playback_key("p"), Some(PlaybackAction::PlayPause));
    assert_eq!(playback_key("s"), Some(PlaybackAction::Stop));
    assert_eq!(playback_key(","), Some(PlaybackAction::Step(-1)));
    assert_eq!(playback_key("."), Some(PlaybackAction::Step(1)));
    assert_eq!(playback_key("["), Some(PlaybackAction::Slower));
    assert_eq!(playback_key("]"), Some(PlaybackAction::Faster));
    assert_eq!(playback_key("x"), None);
    assert_eq!(
        playback_key("left"),
        None,
        "arrows belong to the camera and the table"
    );
}

#[test]
fn position_keys_step_jump_and_go_to_the_ends() {
    assert_eq!(position_key("left"), Some(PlaybackAction::Step(-1)));
    assert_eq!(position_key("right"), Some(PlaybackAction::Step(1)));
    assert_eq!(position_key("pageup"), Some(PlaybackAction::Step(-10)));
    assert_eq!(position_key("pagedown"), Some(PlaybackAction::Step(10)));
    assert_eq!(position_key("home"), Some(PlaybackAction::Seek(0.0)));
    assert_eq!(position_key("end"), Some(PlaybackAction::Seek(1.0)));
    assert_eq!(position_key("p"), None);
}

/// Orbit rows: object A has five epochs, object B has three (1.5 is not on A's grid).
fn orbit_model() -> OrbitPlotModel {
    let frame = PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "Orbit".to_owned(),
        kind: PlotKind::OrbitView,
        curves: Vec::new(),
        objects: vec!["A".to_owned(), "B".to_owned()],
        x_axis: String::new(),
        y_axis: String::new(),
    };
    let row = |object: &str, epoch: f64, x: f64| OrbitPoint {
        epoch,
        object: object.to_owned(),
        position: [x, 0.0, 0.0],
        velocity: [0.0; 3],
        reference: None,
    };
    let mut model = OrbitPlotModel::from_open(&frame);
    model.append(vec![
        row("A", 0.0, 10.0),
        row("B", 0.0, 20.0),
        row("A", 1.0, 11.0),
        row("A", 2.0, 12.0),
        row("B", 1.5, 21.5),
        row("A", 3.0, 13.0),
        row("A", 4.0, 14.0),
        row("B", 3.0, 23.0),
    ]);
    model
}

/// A camera that looks straight down the x axis, so a point at x is shown right of centre.
fn level_camera() -> OrbitCamera {
    OrbitCamera {
        yaw: 0.0,
        pitch: 0.0,
        zoom: 1.0,
        pan: [0.0, 0.0],
        extent: 1.0,
        frame: None,
        distance: None,
    }
}

fn screen(camera: &OrbitCamera, x: f32) -> (f32, f32) {
    let p = camera
        .project([x, 0.0, 0.0], 100.0, 100.0, 0.0)
        .expect("in front of the camera");
    (p.x, p.y)
}

#[test]
fn orbit_objects_with_different_row_counts_line_up_by_epoch() {
    let model = orbit_model();
    assert_eq!(model.timeline(), [0.0, 1.0, 1.5, 2.0, 3.0, 4.0]);
    let camera = level_camera();
    let plan = orbit_scene::plan_at(&model, &camera, (100.0, 100.0), 0.0, Some(2.0));
    // At epoch 2, A is at 12. B's last row at or before 2 is epoch 1.5, at 21.5.
    // Row-number alignment would have put B at its third row, epoch 3, which is later.
    assert_eq!(plan.trails[0].marker, Some(screen(&camera, 12.0)));
    assert_eq!(plan.trails[1].marker, Some(screen(&camera, 21.5)));
}

#[test]
fn a_trail_ends_at_the_cursor_and_its_marker_sits_on_that_end() {
    let model = orbit_model();
    let camera = level_camera();
    let plan = orbit_scene::plan_at(&model, &camera, (100.0, 100.0), 0.0, Some(2.0));
    for trail in &plan.trails {
        let end = trail.runs.last().and_then(|run| run.last());
        assert_eq!(end, trail.marker.as_ref(), "object {}", trail.object);
    }
    // A's visible points are epochs 0, 1 and 2, so its run has those three points.
    assert_eq!(plan.trails[0].runs[0].len(), 3);
}

#[test]
fn no_cursor_draws_every_row_and_a_cursor_before_the_data_draws_none() {
    let model = orbit_model();
    let camera = level_camera();
    let full = orbit_scene::plan_at(&model, &camera, (100.0, 100.0), 0.0, None);
    assert_eq!(full.trails[0].marker, Some(screen(&camera, 14.0)));
    assert_eq!(full.trails[1].marker, Some(screen(&camera, 23.0)));
    let early = orbit_scene::plan_at(&model, &camera, (100.0, 100.0), 0.0, Some(-1.0));
    for trail in &early.trails {
        assert!(trail.runs.is_empty());
        assert_eq!(trail.marker, None);
    }
}

#[test]
fn the_orbit_timeline_is_sorted_and_skips_non_finite_epochs() {
    let mut model = orbit_model();
    let frame_row = OrbitPoint {
        epoch: f64::NAN,
        object: "A".to_owned(),
        position: [1.0, 0.0, 0.0],
        velocity: [0.0; 3],
        reference: None,
    };
    model.append(vec![frame_row]);
    assert_eq!(model.timeline(), [0.0, 1.0, 1.5, 2.0, 3.0, 4.0]);
}

/// Ground rows for two objects. Epochs are text: "e0" to "e4" first appear in that order.
/// A has every epoch. B has e0, e2 and e4 only.
fn ground_model() -> GroundTrackModel {
    let point = |object: &str, epoch: &str, longitude_deg: f64| GroundPoint {
        object: object.to_owned(),
        epoch: epoch.to_owned(),
        latitude_deg: 0.0,
        longitude_deg,
    };
    let mut model = GroundTrackModel::new("Track", &["A".to_owned(), "B".to_owned()]);
    model.append(vec![
        point("A", "e0", -90.0),
        point("B", "e0", 90.0),
        point("A", "e1", -80.0),
        point("A", "e2", -70.0),
        point("B", "e2", 100.0),
        point("A", "e3", -60.0),
        point("A", "e4", -50.0),
        point("B", "e4", 110.0),
    ]);
    model
}

#[test]
fn ground_objects_with_different_row_counts_line_up_by_epoch() {
    let model = ground_model();
    assert_eq!(model.timeline(), [0.0, 1.0, 2.0, 3.0, 4.0]);
    assert_eq!(model.epoch_label(2.0), "e2");
    let plan = ground_scene::build_plan_at(&model, &[], 360.0, 180.0, Some(2.0));
    // B's marker is its e2 row. Row-number alignment would have picked its third row, e4.
    let expected = ground_scene::project(0.0, 100.0, 360.0, 180.0);
    assert_eq!(plan.trails[1].marker, Some(expected));
    assert_eq!(
        plan.trails[1].runs.last().and_then(|run| run.last()),
        Some(&expected)
    );
}

#[test]
fn ground_no_cursor_draws_every_row() {
    let model = ground_model();
    let full = ground_scene::build_plan_at(&model, &[], 360.0, 180.0, None);
    assert_eq!(
        full.trails[1].marker,
        Some(ground_scene::project(0.0, 110.0, 360.0, 180.0))
    );
    let early = ground_scene::build_plan_at(&model, &[], 360.0, 180.0, Some(-1.0));
    assert!(early.trails.iter().all(|trail| trail.marker.is_none()));
}

#[test]
fn ground_timeline_follows_first_arrival_of_each_epoch() {
    let model = ground_model();
    assert_eq!(model.rows()[7].key(), 4.0);
    assert_eq!(model.epoch_label(4.0), "e4");
    assert_eq!(model.epoch_label(9.0), "");
}
