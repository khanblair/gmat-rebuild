use engine_protocol::{OrbitPoint, PlotKind, PlotOpenFrame};

use super::*;

fn open(objects: &[&str]) -> OrbitPlotModel {
    OrbitPlotModel::from_open(&PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "Orbit".to_owned(),
        kind: PlotKind::OrbitView,
        curves: Vec::new(),
        objects: objects.iter().map(|o| (*o).to_owned()).collect(),
        x_axis: String::new(),
        y_axis: String::new(),
    })
}

fn sample(object: &str, epoch: f64, position: [f64; 3]) -> OrbitPoint {
    OrbitPoint {
        epoch,
        object: object.to_owned(),
        position,
        velocity: [0.0; 3],
        reference: None,
    }
}

#[test]
fn objects_from_the_frame_come_first_in_frame_order() {
    let model = open(&["Sat", "Moon"]);
    assert_eq!(model.objects(), ["Sat".to_owned(), "Moon".to_owned()]);
    assert_eq!(model.object_count(), 2);
    assert!(model.is_empty());
}

#[test]
fn rows_keep_arrival_order_across_objects() {
    let mut model = open(&[]);
    model.append(vec![
        sample("A", 1.0, [1.0, 0.0, 0.0]),
        sample("B", 2.0, [2.0, 0.0, 0.0]),
    ]);
    model.append(vec![sample("A", 3.0, [3.0, 0.0, 0.0])]);
    let epochs: Vec<f64> = model.rows().iter().map(|r| r.epoch).collect();
    assert_eq!(epochs, [1.0, 2.0, 3.0]);
    let objects: Vec<usize> = model.rows().iter().map(|r| r.object).collect();
    assert_eq!(objects, [0, 1, 0]);
    assert_eq!(model.objects().len(), 2);
    assert_eq!(model.len(), 3);
}

#[test]
fn each_append_bumps_the_revision() {
    let mut model = open(&[]);
    let before = model.revision();
    model.append(vec![sample("A", 0.0, [1.0, 0.0, 0.0])]);
    assert_eq!(model.revision(), before + 1);
}

#[test]
fn extent_is_the_largest_finite_radius() {
    let mut model = open(&[]);
    model.append(vec![sample("A", 0.0, [3.0, 4.0, 0.0])]);
    assert!((model.extent() - 5.0).abs() < 1e-12);
    model.append(vec![sample("A", 1.0, [1.0, 1.0, 1.0])]);
    assert!((model.extent() - 5.0).abs() < 1e-12);
}

#[test]
fn non_finite_positions_do_not_spoil_the_extent() {
    let mut model = open(&[]);
    model.append(vec![
        sample("A", 0.0, [f64::NAN, 0.0, 0.0]),
        sample("A", 1.0, [f64::INFINITY, 0.0, 0.0]),
        sample("A", 2.0, [2.0, 0.0, 0.0]),
    ]);
    assert!((model.extent() - 2.0).abs() < 1e-12);
    assert!(!model.rows()[0].position_is_finite());
    assert!(model.rows()[2].position_is_finite());
    assert_eq!(model.len(), 3, "non-finite rows are still stored");
}

#[test]
fn table_text_is_the_engine_value() {
    let mut model = open(&[]);
    model.append(vec![sample("Sat", 21545.0, [7000.5, -0.1, f64::NAN])]);
    let row = &model.rows()[0];
    assert_eq!(model.cell_text(row, 0), "Sat");
    assert_eq!(model.cell_text(row, 1), "21545");
    assert_eq!(model.cell_text(row, 2), "7000.5");
    assert_eq!(model.cell_text(row, 3), "-0.1");
    assert_eq!(model.cell_text(row, 4), "no value");
}

#[test]
fn column_names_match_the_table() {
    assert_eq!(COLUMN_NAMES, ["Object", "Epoch", "X", "Y", "Z"]);
}

#[test]
fn dropped_count_is_recorded() {
    let mut model = open(&[]);
    assert_eq!(model.dropped(), 0);
    model.set_dropped(7);
    assert_eq!(model.dropped(), 7);
}
