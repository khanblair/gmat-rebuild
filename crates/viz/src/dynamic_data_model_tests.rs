use super::*;

fn limits(warn: (f64, f64), crit: (f64, f64)) -> Limits {
    Limits {
        warn_low: warn.0,
        warn_high: warn.1,
        crit_low: crit.0,
        crit_high: crit.1,
    }
}

fn numeric(label: &str, value: f64) -> CellUpdate {
    CellUpdate {
        label: label.to_owned(),
        value: value.to_string(),
        reading: Some(value),
    }
}

#[test]
fn a_value_inside_both_limits_is_normal() {
    let l = limits((-1.0, 1.0), (-2.0, 2.0));
    assert_eq!(l.classify(0.5), Level::Normal);
}

#[test]
fn a_value_equal_to_a_limit_is_in_range() {
    let l = limits((-1.0, 1.0), (-2.0, 2.0));
    assert_eq!(l.classify(1.0), Level::Normal);
    assert_eq!(l.classify(-1.0), Level::Normal);
    // 2.0 equals the critical limit, so it is not critical; it is past the warning limit.
    assert_eq!(l.classify(2.0), Level::Warning);
    assert_eq!(l.classify(-2.0), Level::Warning);
}

#[test]
fn a_value_past_a_warning_limit_is_a_warning_on_either_side() {
    let l = limits((-1.0, 1.0), (-2.0, 2.0));
    assert_eq!(l.classify(1.5), Level::Warning);
    assert_eq!(l.classify(-1.5), Level::Warning);
}

#[test]
fn a_value_past_a_critical_limit_is_critical_on_either_side() {
    let l = limits((-1.0, 1.0), (-2.0, 2.0));
    assert_eq!(l.classify(2.5), Level::Critical);
    assert_eq!(l.classify(-2.5), Level::Critical);
}

#[test]
fn critical_is_tested_before_warning() {
    // Past both sets of limits: GMAT shows the critical colour, so critical wins.
    let l = limits((-1.0, 1.0), (-2.0, 2.0));
    assert_eq!(l.classify(3.0), Level::Critical);
}

#[test]
fn nan_is_never_past_a_limit() {
    let l = limits((-1.0, 1.0), (-2.0, 2.0));
    assert_eq!(l.classify(f64::NAN), Level::Normal);
}

#[test]
fn unset_limits_flag_only_values_beyond_gmats_infinity() {
    let l = Limits::default();
    assert_eq!(l.classify(1.0e300), Level::Normal);
    assert_eq!(l.classify(-1.0e300), Level::Normal);
    assert_eq!(
        l.classify(f64::INFINITY),
        Level::Critical,
        "as in GMAT, +inf is past 9.999e300"
    );
}

#[test]
fn a_text_value_is_never_past_a_limit() {
    let cell = Cell {
        label: "Status".to_owned(),
        value: "Nominal".to_owned(),
        reading: None,
        limits: limits((-1.0, 1.0), (-2.0, 2.0)),
    };
    assert_eq!(cell.level(), Level::Normal);
}

#[test]
fn a_new_grid_is_empty_and_has_the_size_asked_for() {
    let grid = Grid::new(3, 4).expect("grid");
    assert_eq!((grid.rows(), grid.cols()), (3, 4));
    assert_eq!(grid.cell(2, 3), Some(&Cell::default()));
}

#[test]
fn a_grid_needs_at_least_one_row_and_one_column() {
    assert!(Grid::new(0, 4).is_none());
    assert!(Grid::new(3, 0).is_none());
}

#[test]
fn a_cell_outside_the_grid_is_none() {
    let grid = Grid::new(3, 4).expect("grid");
    assert!(grid.cell(3, 0).is_none());
    assert!(grid.cell(0, 4).is_none());
}

#[test]
fn an_update_changes_only_its_own_cell() {
    let mut grid = Grid::new(2, 3).expect("grid");
    grid.update(1, 2, numeric("Sma", 7000.0)).expect("in range");
    let changed = grid.cell(1, 2).expect("cell");
    assert_eq!(changed.label, "Sma");
    assert_eq!(changed.value, "7000");
    assert_eq!(changed.reading, Some(7000.0));
    for row in 0..2 {
        for col in 0..3 {
            if (row, col) != (1, 2) {
                assert_eq!(
                    grid.cell(row, col),
                    Some(&Cell::default()),
                    "({row}, {col})"
                );
            }
        }
    }
}

#[test]
fn an_update_outside_the_grid_is_refused_and_changes_nothing() {
    let mut grid = Grid::new(2, 3).expect("grid");
    let before = grid.clone();
    assert_eq!(
        grid.update(2, 0, numeric("Sma", 1.0)),
        Err(OutOfRange { row: 2, col: 0 })
    );
    assert_eq!(
        grid.set_limits(0, 3, Limits::default()),
        Err(OutOfRange { row: 0, col: 3 })
    );
    assert_eq!(grid, before);
}

#[test]
fn an_update_keeps_the_limits_of_its_cell() {
    let mut grid = Grid::new(1, 1).expect("grid");
    grid.set_limits(0, 0, limits((-1.0, 1.0), (-2.0, 2.0)))
        .expect("in range");
    grid.update(0, 0, numeric("Ecc", 1.5)).expect("in range");
    assert_eq!(grid.cell(0, 0).map(Cell::level), Some(Level::Warning));
}

#[test]
fn a_thousand_cells_can_all_be_updated() {
    let mut grid = Grid::new(100, 10).expect("grid");
    assert_eq!(grid.rows() * grid.cols(), 1000);
    for row in 0..100 {
        for col in 0..10 {
            grid.update(row, col, numeric("x", (row * 10 + col) as f64))
                .expect("in range");
        }
    }
    assert_eq!(grid.cell(99, 9).and_then(|c| c.reading), Some(999.0));
}

#[test]
fn arrow_keys_move_one_cell_and_stop_at_the_edges() {
    assert_eq!(cursor_after_key("right", (0, 0), 2, 3), Some((0, 1)));
    assert_eq!(cursor_after_key("down", (0, 0), 2, 3), Some((1, 0)));
    assert_eq!(cursor_after_key("left", (0, 0), 2, 3), Some((0, 0)));
    assert_eq!(cursor_after_key("up", (0, 0), 2, 3), Some((0, 0)));
    assert_eq!(cursor_after_key("right", (1, 2), 2, 3), Some((1, 2)));
    assert_eq!(cursor_after_key("down", (1, 2), 2, 3), Some((1, 2)));
}

#[test]
fn other_keys_do_not_move_the_cursor() {
    assert_eq!(cursor_after_key("tab", (0, 0), 2, 3), None);
    assert_eq!(cursor_after_key("p", (0, 0), 2, 3), None);
}
