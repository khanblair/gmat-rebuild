use super::*;

fn point(object: &str, epoch: &str, latitude_deg: f64, longitude_deg: f64) -> GroundPoint {
    GroundPoint {
        object: object.to_owned(),
        epoch: epoch.to_owned(),
        latitude_deg,
        longitude_deg,
    }
}

fn model() -> GroundTrackModel {
    GroundTrackModel::new("Track", &["Sat".to_owned(), "Sat2".to_owned()])
}

#[test]
fn object_names_get_their_indexes_in_frame_order() {
    let model = model();
    assert_eq!(model.objects(), ["Sat".to_owned(), "Sat2".to_owned()]);
}

#[test]
fn rows_are_kept_in_arrival_order_and_appending_adds_to_them() {
    let mut model = model();
    model.append(vec![
        point("Sat", "a", 1.0, 2.0),
        point("Sat2", "b", 3.0, 4.0),
    ]);
    model.append(vec![point("Sat", "c", 5.0, 6.0)]);
    let epochs: Vec<&str> = model.rows().iter().map(|r| r.epoch.as_str()).collect();
    assert_eq!(epochs, ["a", "b", "c"]);
    assert_eq!(model.len(), 3);
}

#[test]
fn an_unknown_object_name_gets_a_new_index() {
    let mut model = model();
    model.append(vec![point("Probe", "a", 1.0, 2.0)]);
    assert_eq!(model.objects().len(), 3);
    assert_eq!(model.rows()[0].object, 2);
}

#[test]
fn a_longitude_outside_the_range_is_wrapped() {
    assert_eq!(wrap_longitude(190.0), -170.0);
    assert_eq!(wrap_longitude(-190.0), 170.0);
    assert_eq!(wrap_longitude(540.0), -180.0);
    assert_eq!(wrap_longitude(-45.0), -45.0);
    assert_eq!(wrap_longitude(180.0), 180.0);
}

#[test]
fn a_wrapped_longitude_is_what_the_model_stores() {
    let mut model = model();
    model.append(vec![point("Sat", "a", 0.0, 190.0)]);
    assert_eq!(model.rows()[0].longitude_deg, -170.0);
}

#[test]
fn a_non_finite_value_is_kept_as_nan_and_prints_as_no_value() {
    let mut model = model();
    model.append(vec![point("Sat", "a", f64::NAN, 10.0)]);
    let row = &model.rows()[0];
    assert!(!row.is_finite());
    assert_eq!(model.cell_text(row, 2), "no value");
    assert_eq!(model.cell_text(row, 3), "10");
}

#[test]
fn table_text_gives_object_epoch_latitude_and_longitude() {
    let mut model = model();
    model.append(vec![point("Sat2", "21 Dec 2026", -12.5, 33.25)]);
    let row = &model.rows()[0];
    let cells: Vec<String> = (0..GROUND_COLUMN_NAMES.len())
        .map(|column| model.cell_text(row, column))
        .collect();
    assert_eq!(cells, ["Sat2", "21 Dec 2026", "-12.5", "33.25"]);
}

#[test]
fn latitude_is_clamped_to_the_poles() {
    assert_eq!(clamp_latitude(95.0), 90.0);
    assert_eq!(clamp_latitude(-120.0), -90.0);
    assert!(clamp_latitude(f64::NAN).is_nan());
}
