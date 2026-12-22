use super::*;
use crate::dynamic_data_model::Level;

fn update(label: &str, value: f64) -> CellUpdate {
    CellUpdate {
        label: label.to_owned(),
        value: value.to_string(),
        reading: Some(value),
    }
}

#[test]
fn a_new_state_is_empty_with_no_grid_and_no_status_line() {
    let state = DynamicDataState::default();
    assert_eq!(state.status(), Status::Empty);
    assert!(state.grid().is_none());
    assert_eq!(state.status_line(), "");
}

#[test]
fn opening_makes_a_streaming_grid_of_the_size_asked_for() {
    let mut state = DynamicDataState::default();
    state.open("Display1", 2, 3);
    assert_eq!(state.status(), Status::Streaming);
    assert_eq!(state.status_line(), "Streaming");
    assert_eq!(state.name(), "Display1");
    let grid = state.grid().expect("grid");
    assert_eq!((grid.rows(), grid.cols()), (2, 3));
}

#[test]
fn a_display_with_no_cells_is_an_error() {
    let mut state = DynamicDataState::default();
    state.open("Display1", 0, 3);
    assert_eq!(state.status(), Status::Error);
    assert_eq!(
        state.error(),
        Some("Display1 needs at least one row and one column.")
    );
    assert!(state.grid().is_none());
}

#[test]
fn an_update_changes_its_cell_while_streaming() {
    let mut state = DynamicDataState::default();
    state.open("Display1", 2, 2);
    state.update(0, 1, update("Ecc", 0.25)).expect("in range");
    let cell = state.grid().and_then(|g| g.cell(0, 1)).expect("cell");
    assert_eq!(cell.label, "Ecc");
    assert_eq!(state.status(), Status::Streaming);
}

#[test]
fn an_update_outside_the_grid_is_refused_and_the_state_stays() {
    let mut state = DynamicDataState::default();
    state.open("Display1", 2, 2);
    let result = state.update(5, 0, update("Ecc", 0.25));
    assert_eq!(
        result,
        Err(UpdateError::OutOfRange(OutOfRange { row: 5, col: 0 }))
    );
    assert_eq!(state.status(), Status::Streaming);
    assert!(state.error().is_none());
}

#[test]
fn an_update_before_opening_is_an_error() {
    let mut state = DynamicDataState::default();
    assert_eq!(
        state.update(0, 0, update("Ecc", 0.25)),
        Err(UpdateError::NotOpen)
    );
    assert_eq!(state.status(), Status::Error);
}

#[test]
fn ending_fills_the_grid_and_late_updates_keep_it_filled() {
    let mut state = DynamicDataState::default();
    state.open("Display1", 1, 1);
    state.end();
    assert_eq!(state.status(), Status::Filled);
    assert_eq!(state.status_line(), "Filled");
    state.update(0, 0, update("Ecc", 0.25)).expect("in range");
    assert_eq!(state.status(), Status::Filled);
}

#[test]
fn ending_before_opening_is_an_error() {
    let mut state = DynamicDataState::default();
    state.end();
    assert_eq!(state.status(), Status::Error);
}

#[test]
fn a_limit_set_on_a_cell_is_used_for_its_level() {
    let mut state = DynamicDataState::default();
    state.open("Display1", 1, 1);
    let limits = Limits {
        warn_low: -1.0,
        warn_high: 1.0,
        crit_low: -2.0,
        crit_high: 2.0,
    };
    state.set_limits(0, 0, limits).expect("in range");
    state.update(0, 0, update("Ecc", 1.5)).expect("in range");
    let level = state.grid().and_then(|g| g.cell(0, 0)).map(|c| c.level());
    assert_eq!(level, Some(Level::Warning));
}
