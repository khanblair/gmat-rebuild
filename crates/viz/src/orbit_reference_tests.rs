use engine_protocol::{OrbitPoint, OrbitReference, PlotKind, PlotOpenFrame, ViewOptions};

use super::*;
use crate::orbit_camera::OrbitCamera;
use crate::orbit_scene;

const W: f32 = 100.0;
const H: f32 = 100.0;

fn camera() -> OrbitCamera {
    OrbitCamera::default()
}

fn model(view: Option<ViewOptions>, points: Vec<OrbitPoint>) -> OrbitPlotModel {
    let frame = PlotOpenFrame {
        name: "Orbit".to_owned(),
        kind: PlotKind::OrbitView,
        curves: Vec::new(),
        objects: vec!["Sat".to_owned()],
        x_axis: String::new(),
        y_axis: String::new(),
        satellites: 0,
        max_rows: 0,
        max_cols: 0,
        central_body: Some("Earth".to_owned()),
        view,
    };
    let mut model = OrbitPlotModel::from_open(&frame);
    model.append(points);
    model
}

fn on(configure: impl FnOnce(&mut ViewOptions)) -> ViewOptions {
    let mut view = ViewOptions::default();
    configure(&mut view);
    view
}

fn sample(epoch: f64, reference: Option<OrbitReference>) -> OrbitPoint {
    OrbitPoint {
        epoch,
        object: "Sat".to_owned(),
        position: [1.0, 0.0, 0.0],
        velocity: [0.0; 3],
        reference,
    }
}

fn lines_of(lines: &[ReferenceLine], kind: ReferenceKind) -> usize {
    lines.iter().filter(|line| line.kind == kind).count()
}

fn draw(model: &OrbitPlotModel, cursor: Option<f64>) -> Vec<ReferenceLine> {
    let camera = camera();
    reference_lines(model, cursor, camera.extent, |p| {
        camera.project(p, W, H, 0.0)
    })
}

#[test]
fn a_missing_view_block_draws_no_reference_line() {
    let model = model(None, vec![sample(1.0, None)]);
    assert_eq!(model.view(), ViewOptions::default());
    assert!(draw(&model, None).is_empty());
}

#[test]
fn each_axis_is_one_line_through_the_origin() {
    let model = model(Some(on(|v| v.axes = true)), Vec::new());
    let lines = draw(&model, None);
    assert_eq!(lines_of(&lines, ReferenceKind::Axis), 3);
    assert_eq!(lines.len(), 3);
}

#[test]
fn the_xy_plane_is_drawn_as_its_four_edges() {
    let model = model(Some(on(|v| v.xy_plane = true)), Vec::new());
    let lines = draw(&model, None);
    assert_eq!(lines_of(&lines, ReferenceKind::XyPlane), 4);
    assert_eq!(lines.len(), 4);
}

#[test]
fn one_epoch_draws_the_ecliptic_from_gmat_normal() {
    let view = Some(on(|v| v.ecliptic_plane = true));
    let one = model(
        view,
        vec![sample(
            1.0,
            Some(OrbitReference {
                sun: None,
                ecliptic_normal: Some([0.0, 0.0, 1.0]),
            }),
        )],
    );
    let lines = draw(&one, None);
    assert_eq!(lines_of(&lines, ReferenceKind::Ecliptic), 4);
}

#[test]
fn ecliptic_orientation_follows_the_cursor_epoch() {
    let view = Some(on(|v| v.ecliptic_plane = true));
    let model = model(
        view,
        vec![
            sample(
                1.0,
                Some(OrbitReference {
                    sun: None,
                    ecliptic_normal: Some([0.0, 0.0, 1.0]),
                }),
            ),
            sample(
                2.0,
                Some(OrbitReference {
                    sun: None,
                    ecliptic_normal: Some([0.0, 1.0, 0.0]),
                }),
            ),
        ],
    );
    let first = draw(&model, Some(1.5));
    let last = draw(&model, None);
    assert_eq!(lines_of(&first, ReferenceKind::Ecliptic), 4);
    assert_eq!(lines_of(&last, ReferenceKind::Ecliptic), 4);
    assert_ne!(first, last);
}

#[test]
fn the_sun_line_uses_reference_data_without_sun_rows() {
    let view = Some(on(|v| v.sun_line = true));
    let sun = model(
        view,
        vec![
            sample(
                1.0,
                Some(OrbitReference {
                    sun: Some([1.0, 0.0, 0.0]),
                    ecliptic_normal: None,
                }),
            ),
            sample(
                2.0,
                Some(OrbitReference {
                    sun: Some([0.0, 1.0, 0.0]),
                    ecliptic_normal: None,
                }),
            ),
        ],
    );
    let camera = camera();
    let end_x = camera
        .project([1.0, 0.0, 0.0], W, H, 0.0)
        .expect("in front");
    let end_y = camera
        .project([0.0, 1.0, 0.0], W, H, 0.0)
        .expect("in front");

    let at_first = draw(&sun, Some(1.5));
    assert_eq!(lines_of(&at_first, ReferenceKind::SunLine), 1);
    let last = at_first[0].run.last().copied().expect("a point");
    assert!((last.0 - end_x.x).abs() < 1e-3 && (last.1 - end_x.y).abs() < 1e-3);

    let latest = draw(&sun, None);
    let last = latest[0].run.last().copied().expect("a point");
    assert!((last.0 - end_y.x).abs() < 1e-3 && (last.1 - end_y.y).abs() < 1e-3);
}

#[test]
fn missing_reference_means_no_sun_line() {
    let model = model(Some(on(|v| v.sun_line = true)), Vec::new());
    assert!(draw(&model, None).is_empty());
}

#[test]
fn each_kind_has_its_own_dash() {
    let kinds = [
        ReferenceKind::Axis,
        ReferenceKind::XyPlane,
        ReferenceKind::Ecliptic,
        ReferenceKind::SunLine,
    ];
    for (index, kind) in kinds.iter().enumerate() {
        for other in &kinds[index + 1..] {
            assert_ne!(kind.dash(), other.dash());
        }
    }
}

#[test]
fn the_grid_is_drawn_only_when_the_script_turns_it_on() {
    let camera = camera();
    let off = model(None, Vec::new());
    assert!(orbit_scene::plan(&off, &camera, W, H, 1.0).grid.is_empty());
    let on_model = model(Some(on(|v| v.grid = true)), Vec::new());
    assert!(
        !orbit_scene::plan(&on_model, &camera, W, H, 1.0)
            .grid
            .is_empty()
    );
}
