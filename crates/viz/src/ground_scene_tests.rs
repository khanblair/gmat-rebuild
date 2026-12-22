use std::time::Instant;

use super::*;
use crate::ground_model::{GroundPoint, GroundTrackModel};

const W: f32 = 360.0;
const H: f32 = 180.0;

fn model_with(points: Vec<(f64, f64)>) -> GroundTrackModel {
    let mut model = GroundTrackModel::new("Track", &["Sat".to_owned()]);
    model.append(
        points
            .into_iter()
            .map(|(lat, lon)| sample("Sat", lat, lon, 0))
            .collect(),
    );
    model
}

fn sample(object: &str, latitude_deg: f64, longitude_deg: f64, index: usize) -> GroundPoint {
    GroundPoint {
        object: object.to_owned(),
        epoch: index.to_string(),
        latitude_deg,
        longitude_deg,
    }
}

fn station(latitude_deg: f64, longitude_deg: f64) -> GroundStation {
    GroundStation {
        name: "Kampala".to_owned(),
        latitude_deg,
        longitude_deg,
    }
}

fn pixel(latitude_deg: f64, longitude_deg: f64) -> (f32, f32) {
    project(latitude_deg, longitude_deg, W, H)
}

#[test]
fn the_projection_puts_the_corners_of_the_map_at_the_corners_of_the_view() {
    assert_eq!(pixel(90.0, -180.0), (0.0, 0.0));
    assert_eq!(pixel(-90.0, 180.0), (W, H));
    assert_eq!(pixel(0.0, 0.0), (W / 2.0, H / 2.0));
}

#[test]
fn the_grid_has_seven_parallels_and_thirteen_meridians() {
    let plan = build_plan(&model_with(Vec::new()), &[], W, H);
    assert_eq!(plan.grid.len(), 7 + 13);
    assert!(plan.grid.iter().all(|line| line.len() == 2));
}

#[test]
fn a_track_is_one_run_when_it_stays_on_one_side_of_the_date_line() {
    let model = model_with(vec![(0.0, 10.0), (1.0, 20.0), (2.0, 30.0)]);
    let plan = build_plan(&model, &[], W, H);
    assert_eq!(plan.trails[0].runs.len(), 1);
    assert_eq!(plan.trails[0].runs[0].len(), 3);
}

#[test]
fn a_crossing_of_the_date_line_splits_the_track_with_no_line_across_the_map() {
    let model = model_with(vec![
        (0.0, 170.0),
        (0.0, 179.0),
        (0.0, -179.0),
        (0.0, -170.0),
    ]);
    let plan = build_plan(&model, &[], W, H);
    let runs = &plan.trails[0].runs;
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert_eq!(runs[0], vec![pixel(0.0, 170.0), pixel(0.0, 179.0)]);
    assert_eq!(runs[1], vec![pixel(0.0, -179.0), pixel(0.0, -170.0)]);
}

#[test]
fn a_non_finite_value_breaks_the_track() {
    let model = model_with(vec![
        (0.0, 10.0),
        (1.0, 20.0),
        (f64::NAN, 30.0),
        (2.0, 40.0),
        (3.0, 50.0),
    ]);
    let plan = build_plan(&model, &[], W, H);
    assert_eq!(plan.trails[0].runs.len(), 2);
    assert!(
        !plan.trails[0]
            .runs
            .iter()
            .any(|run| run.contains(&pixel(0.0, 30.0)))
    );
}

#[test]
fn the_marker_sits_on_the_latest_point_when_it_is_finite() {
    let model = model_with(vec![(0.0, 10.0), (5.0, 15.0), (f64::NAN, 0.0)]);
    let plan = build_plan(&model, &[], W, H);
    assert_eq!(plan.trails[0].marker, None);

    let model = model_with(vec![(0.0, 10.0), (5.0, 15.0)]);
    let plan = build_plan(&model, &[], W, H);
    assert_eq!(plan.trails[0].marker, Some(pixel(5.0, 15.0)));
}

#[test]
fn stations_are_placed_and_a_non_finite_station_is_skipped() {
    let stations = [station(0.0, 0.0), station(f64::NAN, 0.0)];
    let plan = build_plan(&model_with(Vec::new()), &stations, W, H);
    assert_eq!(plan.stations, vec![pixel(0.0, 0.0)]);
}

/// Points on `objects` tracks of `total` in all. Each track walks once from -180 to 180
/// longitude, so the cost is measured without a date-line cut.
fn tracks(total: usize, objects: usize) -> Vec<GroundPoint> {
    let per_object = total / objects;
    (0..total)
        .map(|i| {
            let object = i % objects;
            let step = i / objects;
            let longitude = -180.0 + step as f64 * 360.0 / per_object as f64;
            let latitude = 50.0 * (step as f64 * 0.001 + object as f64).sin();
            sample(&format!("Sat{object}"), latitude, longitude, i)
        })
        .collect()
}

fn big_model(total: usize) -> GroundTrackModel {
    let objects: Vec<String> = (0..10).map(|k| format!("Sat{k}")).collect();
    let mut model = GroundTrackModel::new("Track", &objects);
    model.append(tracks(total, 10));
    model
}

#[test]
fn drawing_work_is_bounded_for_100k_and_more_points() {
    for total in [100_000_usize, 250_000] {
        let model = big_model(total);
        let plan = build_plan(&model, &[station(0.0, 0.0)], 1000.0, 500.0);
        let runs: usize = plan.trails.iter().map(|t| t.runs.len()).sum();
        let trail_vertices: usize = plan
            .trails
            .iter()
            .flat_map(|t| t.runs.iter())
            .map(Vec::len)
            .sum();
        assert!(
            trail_vertices <= TRAIL_VERTEX_BUDGET + 2 * runs,
            "{total} points: {trail_vertices} trail vertices, {runs} runs"
        );
        assert!(
            plan.primitive_count() <= 200,
            "{total} points: {} paths",
            plan.primitive_count()
        );
        assert_eq!(plan.trails.len(), 10);
    }
}

#[test]
fn a_run_keeps_its_last_point_when_the_budget_thins_it() {
    let model = big_model(100_000);
    let plan = build_plan(&model, &[], 1000.0, 500.0);
    let mut checked = 0;
    for trail in &plan.trails {
        let Some(marker) = trail.marker else {
            continue;
        };
        let last_run = trail.runs.last().expect("a run");
        assert_eq!(last_run.last(), Some(&marker), "object {}", trail.object);
        checked += 1;
    }
    assert_eq!(checked, 10, "every track ends on the map");
}

#[test]
fn one_frame_of_100k_points_is_timed() {
    let model = big_model(100_000);
    let started = Instant::now();
    let plan = build_plan(&model, &[], 1000.0, 500.0);
    let elapsed = started.elapsed();
    println!(
        "ground frame, 100000 points: {elapsed:?} ({} vertices)",
        plan.vertex_count()
    );
    // A generous limit: this checks the frame is not pathological, not that it is fast.
    assert!(elapsed.as_secs_f64() < 30.0, "one frame took {elapsed:?}");
}
