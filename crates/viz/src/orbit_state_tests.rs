use std::rc::Rc;

use engine_protocol::{OrbitPoint, PlotKind, PlotOpenFrame, XyPoint};

use super::*;

fn open_frame(kind: PlotKind) -> PlotOpenFrame {
    PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "Orbit".to_owned(),
        kind,
        curves: Vec::new(),
        objects: vec!["Sat".to_owned()],
        x_axis: String::new(),
        y_axis: String::new(),
    }
}

fn orbit_point(epoch: f64) -> OrbitPoint {
    OrbitPoint {
        epoch,
        object: "Sat".to_owned(),
        position: [7000.0, 0.0, 0.0],
        velocity: [0.0, 7.5, 0.0],
        reference: None,
    }
}

fn orbit_points(from: usize, to: usize) -> PlotPointsFrame {
    PlotPointsFrame::OrbitView {
        name: "Orbit".to_owned(),
        points: (from..to).map(|i| orbit_point(i as f64)).collect(),
    }
}

fn end(dropped_points: u64) -> PlotEndFrame {
    PlotEndFrame {
        dropped_satellites: 0,
        dropped_cells: 0,
        name: "Orbit".to_owned(),
        kind: PlotKind::OrbitView,
        dropped_points,
    }
}

fn stored(state: &OrbitPlotState) -> usize {
    state.model().map_or(0, |model| model.borrow().len())
}

#[test]
fn new_state_is_empty() {
    let state = OrbitPlotState::default();
    assert_eq!(state.status(), Status::Empty);
    assert!(state.model().is_none());
    assert_eq!(state.status_line(), "");
}

#[test]
fn open_then_points_then_end_is_filled() {
    let mut state = OrbitPlotState::default();
    state.open(open_frame(PlotKind::OrbitView));
    assert_eq!(state.status(), Status::Streaming);
    state.points(orbit_points(0, 2));
    assert_eq!(stored(&state), 2);
    state.end(end(7));
    assert_eq!(state.status(), Status::Filled);
    assert_eq!(state.model().map(|m| m.borrow().dropped()), Some(7));
}

#[test]
fn append_does_not_copy_the_stored_rows() {
    // A paint pass holds its own handle. Appending must change the same model in place.
    let mut state = OrbitPlotState::default();
    state.open(open_frame(PlotKind::OrbitView));
    state.points(orbit_points(0, 1000));
    let held = Rc::clone(state.model().expect("model"));
    let before = Rc::as_ptr(&held);
    state.points(orbit_points(1000, 1001));
    let after = state.model().expect("model");
    assert!(
        std::ptr::eq(before, Rc::as_ptr(after)),
        "same model after append"
    );
    assert_eq!(
        held.borrow().len(),
        1001,
        "the held handle sees the new rows"
    );
    assert_eq!(Rc::strong_count(&held), 2, "no second copy of the model");
}

#[test]
fn status_line_shows_count_and_dropped_points() {
    let mut state = OrbitPlotState::default();
    state.open(open_frame(PlotKind::OrbitView));
    state.points(orbit_points(0, 3));
    assert_eq!(state.status_line(), "Streaming: 3 points");
    state.end(end(0));
    assert_eq!(state.status_line(), "3 points");
    state.end(end(1));
    assert_eq!(state.status_line(), "3 points, 1 point dropped");
    state.end(end(12));
    assert_eq!(state.status_line(), "3 points, 12 points dropped");
}

#[test]
fn status_line_uses_singular_for_one_point() {
    let mut state = OrbitPlotState::default();
    state.open(open_frame(PlotKind::OrbitView));
    state.points(orbit_points(0, 1));
    assert_eq!(state.status_line(), "Streaming: 1 point");
}

#[test]
fn xy_plot_becomes_an_error() {
    let mut state = OrbitPlotState::default();
    state.open(open_frame(PlotKind::Xy));
    assert_eq!(state.status(), Status::Error);
    assert_eq!(state.error(), Some("Orbit is not an orbit view."));
}

#[test]
fn xy_points_become_an_error() {
    let mut state = OrbitPlotState::default();
    state.open(open_frame(PlotKind::OrbitView));
    state.points(PlotPointsFrame::Xy {
        name: "Orbit".to_owned(),
        points: vec![XyPoint {
            x: 1.0,
            y: vec![2.0],
        }],
    });
    assert_eq!(state.status(), Status::Error);
}

#[test]
fn points_before_open_are_an_error() {
    let mut state = OrbitPlotState::default();
    state.points(orbit_points(0, 1));
    assert_eq!(state.status(), Status::Error);
}

#[test]
fn late_points_do_not_reopen_a_filled_plot() {
    let mut state = OrbitPlotState::default();
    state.open(open_frame(PlotKind::OrbitView));
    state.end(end(0));
    state.points(orbit_points(0, 1));
    assert_eq!(state.status(), Status::Filled);
}
