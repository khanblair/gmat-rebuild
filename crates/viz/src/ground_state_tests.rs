use super::*;

fn names() -> Vec<String> {
    vec!["Sat".to_owned()]
}

fn batch(count: usize) -> Vec<GroundPoint> {
    (0..count)
        .map(|i| GroundPoint {
            object: "Sat".to_owned(),
            epoch: i.to_string(),
            latitude_deg: 0.0,
            longitude_deg: i as f64,
        })
        .collect()
}

#[test]
fn a_new_state_is_empty_with_no_status_line() {
    let state = GroundTrackState::default();
    assert_eq!(state.status(), Status::Empty);
    assert_eq!(state.status_line(), "");
}

#[test]
fn opening_then_appending_streams_and_counts_the_points() {
    let mut state = GroundTrackState::default();
    state.open("Track", &names());
    assert_eq!(state.status(), Status::Streaming);
    state.append(batch(1));
    assert_eq!(state.status_line(), "Streaming: 1 point");
    state.append(batch(4));
    assert_eq!(state.status_line(), "Streaming: 5 points");
}

#[test]
fn ending_fills_the_track_and_shows_the_dropped_count() {
    let mut state = GroundTrackState::default();
    state.open("Track", &names());
    state.append(batch(10));
    state.end("Track", 3);
    assert_eq!(state.status(), Status::Filled);
    assert_eq!(state.status_line(), "10 points, 3 points dropped");
}

#[test]
fn points_after_the_end_keep_the_track_filled() {
    let mut state = GroundTrackState::default();
    state.open("Track", &names());
    state.end("Track", 0);
    state.append(batch(2));
    assert_eq!(state.status(), Status::Filled);
}

#[test]
fn points_before_the_open_become_an_error() {
    let mut state = GroundTrackState::default();
    state.append(batch(1));
    assert_eq!(state.status(), Status::Error);
    assert_eq!(
        state.error(),
        Some("Points arrived before the track opened.")
    );
}

#[test]
fn ending_before_the_open_becomes_an_error() {
    let mut state = GroundTrackState::default();
    state.end("Track", 0);
    assert_eq!(state.status(), Status::Error);
}

#[test]
fn a_failure_keeps_its_message() {
    let mut state = GroundTrackState::default();
    state.open("Track", &names());
    state.fail("Engine stopped.".to_owned());
    assert_eq!(state.status(), Status::Error);
    assert_eq!(state.error(), Some("Engine stopped."));
}

#[test]
fn appending_does_not_copy_the_stored_rows() {
    let mut state = GroundTrackState::default();
    state.open("Track", &names());
    let handle = state.model().cloned().expect("a model");
    state.append(batch(3));
    assert_eq!(handle.borrow().len(), 3);
}
