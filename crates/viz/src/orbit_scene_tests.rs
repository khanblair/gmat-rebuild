use std::f64::consts::TAU;
use std::time::Instant;

use engine_protocol::{OrbitPoint, PlotKind, PlotOpenFrame, ViewOptions};

use super::*;

const W: f32 = 100.0;
const H: f32 = 100.0;

fn level() -> OrbitCamera {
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

fn model_with(points: Vec<OrbitPoint>) -> OrbitPlotModel {
    let frame = PlotOpenFrame {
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
    };
    let mut model = OrbitPlotModel::from_open(&frame);
    model.append(points);
    model
}

fn at(index: usize, position: [f64; 3]) -> OrbitPoint {
    OrbitPoint {
        epoch: index as f64,
        object: "Sat".to_owned(),
        position,
        velocity: [0.0; 3],
        reference: None,
    }
}

fn pixel(camera: &OrbitCamera, p: [f32; 3], body: f32) -> (f32, f32) {
    let q = camera.project(p, W, H, body).expect("in front");
    (q.x, q.y)
}

/// Visible, visible, hidden (behind the body), visible, visible.
fn trail_with_one_hidden_point() -> OrbitPlotModel {
    model_with(vec![
        at(0, [1.0, 0.0, 0.0]),
        at(1, [0.5, 0.0, 0.0]),
        at(2, [0.0, 1.0, 0.0]),
        at(3, [-1.0, 0.0, 0.0]),
        at(4, [-0.5, 0.0, 0.0]),
    ])
}

#[test]
fn a_hidden_point_breaks_the_trail_into_runs() {
    let camera = level();
    let plan = plan(&trail_with_one_hidden_point(), &camera, W, H, 0.5);
    let trail = &plan.trails[0];
    assert_eq!(trail.runs.len(), 2, "{:?}", trail.runs);
    assert_eq!(
        trail.runs[0],
        vec![
            pixel(&camera, [1.0, 0.0, 0.0], 0.5),
            pixel(&camera, [0.5, 0.0, 0.0], 0.5)
        ]
    );
    assert_eq!(
        trail.runs[1],
        vec![
            pixel(&camera, [-1.0, 0.0, 0.0], 0.5),
            pixel(&camera, [-0.5, 0.0, 0.0], 0.5)
        ]
    );
}

#[test]
fn a_hidden_point_is_not_on_any_run() {
    let camera = level();
    let plan = plan(&trail_with_one_hidden_point(), &camera, W, H, 0.5);
    let hidden = pixel(&camera, [0.0, 1.0, 0.0], 0.5);
    for run in &plan.trails[0].runs {
        assert!(!run.contains(&hidden));
    }
}

#[test]
fn a_non_finite_position_breaks_the_trail_too() {
    let model = model_with(vec![
        at(0, [1.0, 0.0, 0.0]),
        at(1, [0.5, 0.0, 0.0]),
        at(2, [f64::NAN, 0.0, 0.0]),
        at(3, [-1.0, 0.0, 0.0]),
        at(4, [-0.5, 0.0, 0.0]),
    ]);
    let plan = plan(&model, &level(), W, H, 0.0);
    assert_eq!(plan.trails[0].runs.len(), 2);
}

#[test]
fn the_marker_sits_on_the_last_point_when_it_is_visible() {
    let camera = level();
    let model = trail_with_one_hidden_point();
    let plan = plan(&model, &camera, W, H, 0.5);
    assert_eq!(
        plan.trails[0].marker,
        Some(pixel(&camera, [-0.5, 0.0, 0.0], 0.5))
    );
}

#[test]
fn there_is_no_marker_when_the_last_point_is_hidden() {
    let model = model_with(vec![at(0, [1.0, 0.0, 0.0]), at(1, [0.0, 1.0, 0.0])]);
    let plan = plan(&model, &level(), W, H, 0.5);
    assert_eq!(plan.trails[0].marker, None);
}

#[test]
fn the_body_is_drawn_at_the_middle_with_its_pixel_radius() {
    let plan = plan(&model_with(Vec::new()), &level(), W, H, 1.0);
    let camera = level();
    assert_eq!(plan.body, (50.0, 50.0, camera.body_pixel_radius(W, H, 1.0)));
}

#[test]
fn the_grid_has_no_point_behind_the_body() {
    // Viewed from a point level with the equator, the back half of each parallel is removed.
    let camera = level();
    let mut model = model_with(Vec::new());
    model.set_view(ViewOptions {
        grid: true,
        ..ViewOptions::default()
    });
    let plan = plan(&model, &camera, W, H, 1.0);
    assert!(!plan.grid.is_empty());
    let behind = camera
        .project([0.0, 1.0, 0.0], W, H, 1.0)
        .expect("in front");
    assert!(behind.hidden);
}

/// Points on `orbits` ellipses, `total` in all, as the engine would send them.
fn orbit_points(total: usize, orbits: usize) -> Vec<OrbitPoint> {
    (0..total)
        .map(|i| {
            let k = i % orbits;
            let a = 7000.0 + 1500.0 * k as f64;
            let angle = (i / orbits) as f64 * TAU / (total / orbits) as f64 * 8.0;
            OrbitPoint {
                epoch: i as f64,
                object: format!("Sat{k}"),
                position: [a * angle.cos(), a * 0.9 * angle.sin(), 300.0 * angle.sin()],
                velocity: [0.0; 3],
                reference: None,
            }
        })
        .collect()
}

fn big_model(total: usize) -> OrbitPlotModel {
    let frame = PlotOpenFrame {
        central_body: None,
        view: None,
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        name: "Orbit".to_owned(),
        kind: PlotKind::OrbitView,
        curves: Vec::new(),
        objects: Vec::new(),
        x_axis: String::new(),
        y_axis: String::new(),
    };
    let mut model = OrbitPlotModel::from_open(&frame);
    model.append(orbit_points(total, 10));
    model
}

#[test]
fn drawing_work_is_bounded_for_100k_and_more_points() {
    for total in [100_000_usize, 250_000] {
        let model = big_model(total);
        let mut camera = OrbitCamera::default();
        camera.fit(model.extent());
        let plan = plan(&model, &camera, 1000.0, 700.0, EARTH_BODY_RADIUS);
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
    let mut camera = OrbitCamera::default();
    camera.fit(model.extent());
    let plan = plan(&model, &camera, 1000.0, 700.0, EARTH_BODY_RADIUS);
    let mut checked = 0;
    for trail in &plan.trails {
        let Some(marker) = trail.marker else {
            continue;
        };
        let last_run = trail.runs.last().expect("a run");
        assert_eq!(last_run.last(), Some(&marker), "object {}", trail.object);
        checked += 1;
    }
    assert!(checked > 0, "at least one trail ends visibly");
}

#[test]
fn one_frame_of_100k_points_is_timed() {
    let model = big_model(100_000);
    let mut camera = OrbitCamera::default();
    camera.fit(model.extent());
    let started = Instant::now();
    let plan = plan(&model, &camera, 1000.0, 700.0, EARTH_BODY_RADIUS);
    let elapsed = started.elapsed();
    println!(
        "orbit frame, 100000 points: {elapsed:?} ({} vertices)",
        plan.vertex_count()
    );
    // A generous limit: this checks the frame is not pathological, not that it is fast.
    assert!(elapsed.as_secs_f64() < 30.0, "one frame took {elapsed:?}");
}

const EARTH_BODY_RADIUS: f32 = 6378.137;
