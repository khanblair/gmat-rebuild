//! Scene plan for the orbit view: the body, its latitude and longitude grid, and
//! the trails, all in pixels, with the parts behind the body removed.
//!
//! The plan holds no GPUI types, so its size and its cost can be tested. Work
//! is bounded: each frame projects every row once, then keeps at most about
//! `TRAIL_VERTEX_BUDGET` trail vertices, however many points there are.

use crate::orbit_camera::{OrbitCamera, Projected};
use crate::orbit_model::OrbitPlotModel;
use crate::orbit_reference::{ReferenceLine, reference_lines};
use crate::playback::shows;

/// Vertices kept across all trails in one frame, before the last point of each run.
pub const TRAIL_VERTEX_BUDGET: usize = 20_000;
/// Latitudes of the parallels, in degrees.
const PARALLELS_DEG: [f32; 5] = [-60.0, -30.0, 0.0, 30.0, 60.0];
/// Longitude step of the meridians, in degrees. Each meridian runs pole to pole.
const MERIDIAN_STEP_DEG: f32 = 30.0;
/// Segments in one parallel (a full circle) and in one meridian (half a circle).
const PARALLEL_SEGMENTS: usize = 72;
const MERIDIAN_SEGMENTS: usize = 24;

/// A run of connected points, in pixels from the top left of the view.
pub type Polyline = Vec<(f32, f32)>;

/// One object's trail: runs of visible points, and a marker at its last point.
#[derive(Debug, Clone, PartialEq)]
pub struct Trail {
    pub object: usize,
    pub runs: Vec<Polyline>,
    pub marker: Option<(f32, f32)>,
}

/// Everything the view draws in one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ScenePlan {
    /// Centre and radius of the body, in pixels.
    pub body: (f32, f32, f32),
    /// The body's latitude and longitude lines. Empty unless the script turns the grid on.
    pub grid: Vec<Polyline>,
    pub trails: Vec<Trail>,
    /// Axes, planes and the Sun line that the script switches on.
    pub reference: Vec<ReferenceLine>,
}

impl ScenePlan {
    /// Vertices across the grid, the reference lines and all trail runs.
    pub fn vertex_count(&self) -> usize {
        let grid: usize = self.grid.iter().map(Vec::len).sum();
        let reference: usize = self.reference.iter().map(|line| line.run.len()).sum();
        let trails: usize = self
            .trails
            .iter()
            .flat_map(|trail| trail.runs.iter())
            .map(Vec::len)
            .sum();
        grid + reference + trails
    }

    /// Paths and markers to draw, besides the body.
    pub fn primitive_count(&self) -> usize {
        let runs: usize = self.trails.iter().map(|trail| trail.runs.len()).sum();
        let markers = self.trails.iter().filter(|t| t.marker.is_some()).count();
        self.grid.len() + self.reference.len() + runs + markers
    }
}

/// Builds the plan for a view `width` by `height` pixels, with a body of `body_radius` data units.
/// Every row is drawn: the plan is the same as `plan_at` with no cursor.
pub fn plan(
    model: &OrbitPlotModel,
    camera: &OrbitCamera,
    width: f32,
    height: f32,
    body_radius: f32,
) -> ScenePlan {
    plan_at(model, camera, (width, height), body_radius, None)
}

/// As `plan`, but each trail stops at the last row at or before `cursor`, and its
/// marker sits there. Rows are matched by epoch, so objects with different row
/// counts line up. With no cursor, every row is drawn.
pub fn plan_at(
    model: &OrbitPlotModel,
    camera: &OrbitCamera,
    (width, height): (f32, f32),
    body_radius: f32,
    cursor: Option<f64>,
) -> ScenePlan {
    let view = Viewport {
        camera,
        width,
        height,
        body_radius,
    };
    let centre = view.project([0.0; 3]);
    let (cx, cy) = centre.map_or((width * 0.5, height * 0.5), |p| (p.x, p.y));
    let radius = camera.body_pixel_radius(width, height, body_radius);
    let grid = if model.view().grid {
        grid_lines(&view)
    } else {
        Vec::new()
    };
    ScenePlan {
        body: (cx, cy, radius),
        grid,
        trails: trails(model, &view, cursor),
        reference: reference_lines(model, cursor, camera.extent, |p| view.project(p)),
    }
}

/// Where the names of the three axes go, in pixels. Empty when the script draws no axes.
/// A name behind the body is left out.
pub fn axis_names(
    model: &OrbitPlotModel,
    camera: &OrbitCamera,
    (width, height): (f32, f32),
    body_radius: f32,
) -> Vec<(&'static str, (f32, f32))> {
    if !model.view().axes {
        return Vec::new();
    }
    let end = camera.extent;
    [
        ("X", [end, 0.0, 0.0]),
        ("Y", [0.0, end, 0.0]),
        ("Z", [0.0, 0.0, end]),
    ]
    .into_iter()
    .filter_map(|(name, tip)| {
        let point = camera.project(tip, width, height, body_radius)?;
        (!point.hidden).then_some((name, (point.x, point.y)))
    })
    .collect()
}

/// The view a plan is made for: the camera, the size in pixels, and the body radius.
#[derive(Clone, Copy)]
struct Viewport<'a> {
    camera: &'a OrbitCamera,
    width: f32,
    height: f32,
    body_radius: f32,
}

impl Viewport<'_> {
    fn project(&self, p: [f32; 3]) -> Option<Projected> {
        self.camera
            .project(p, self.width, self.height, self.body_radius)
    }
}

/// Parallels and meridians on the body, with the back side removed.
fn grid_lines(view: &Viewport) -> Vec<Polyline> {
    let radius = view.body_radius;
    let mut lines = Vec::new();
    for lat in PARALLELS_DEG {
        let latitude = lat.to_radians();
        let samples = (0..=PARALLEL_SEGMENTS).map(|i| {
            let longitude = i as f32 / PARALLEL_SEGMENTS as f32 * std::f32::consts::TAU;
            surface_point(latitude, longitude, radius)
        });
        push_visible(&mut lines, view, samples);
    }
    let meridians = (360.0 / MERIDIAN_STEP_DEG) as usize;
    for step in 0..meridians {
        let longitude = (step as f32 * MERIDIAN_STEP_DEG).to_radians();
        let samples = (0..=MERIDIAN_SEGMENTS).map(|i| {
            let latitude = (-90.0 + 180.0 * i as f32 / MERIDIAN_SEGMENTS as f32).to_radians();
            surface_point(latitude, longitude, radius)
        });
        push_visible(&mut lines, view, samples);
    }
    lines
}

fn surface_point(latitude: f32, longitude: f32, radius: f32) -> [f32; 3] {
    let (sin_lat, cos_lat) = latitude.sin_cos();
    let (sin_lon, cos_lon) = longitude.sin_cos();
    [
        radius * cos_lat * cos_lon,
        radius * cos_lat * sin_lon,
        radius * sin_lat,
    ]
}

/// Adds the visible parts of a sampled line as polylines. A hidden sample ends the current run.
fn push_visible(
    lines: &mut Vec<Polyline>,
    view: &Viewport,
    samples: impl Iterator<Item = [f32; 3]>,
) {
    let mut run = Polyline::new();
    for sample in samples {
        match view.project(sample) {
            Some(p) if !p.hidden => run.push((p.x, p.y)),
            _ => flush(lines, &mut run),
        }
    }
    flush(lines, &mut run);
}

fn flush(lines: &mut Vec<Polyline>, run: &mut Polyline) {
    if run.len() >= 2 {
        lines.push(std::mem::take(run));
    } else {
        run.clear();
    }
}

/// One trail per object. Hidden and non-finite rows end a run. When there are
/// more rows than the budget, every `stride`-th row of a run is kept, and the
/// last row of each run always is.
fn trails(model: &OrbitPlotModel, view: &Viewport, cursor: Option<f64>) -> Vec<Trail> {
    let rows = model.rows();
    let stride = rows.len().div_ceil(TRAIL_VERTEX_BUDGET).max(1);
    let mut trails: Vec<Trail> = (0..model.object_count())
        .map(|object| Trail {
            object,
            runs: Vec::new(),
            marker: None,
        })
        .collect();
    let mut states: Vec<RunState> = vec![RunState::default(); model.object_count()];
    for row in rows {
        if !shows(cursor, row.key()) {
            continue;
        }
        let state = &mut states[row.object];
        let projected = if row.position_is_finite() {
            view.project(row.position.map(|v| v as f32))
        } else {
            None
        };
        match projected {
            Some(p) if !p.hidden => {
                if state.index.is_multiple_of(stride) {
                    state.kept.push((p.x, p.y));
                }
                state.last = Some((p.x, p.y));
                state.index += 1;
                state.final_point = Some((p.x, p.y));
            }
            _ => {
                state.end_run(&mut trails[row.object].runs);
                state.final_point = None;
            }
        }
    }
    for (object, state) in states.iter_mut().enumerate() {
        state.end_run(&mut trails[object].runs);
        trails[object].marker = state.final_point;
    }
    trails
}

#[derive(Debug, Clone, Default)]
struct RunState {
    kept: Polyline,
    index: usize,
    last: Option<(f32, f32)>,
    final_point: Option<(f32, f32)>,
}

impl RunState {
    /// Closes the current run. Its last visible point is always kept, so the line reaches it.
    fn end_run(&mut self, runs: &mut Vec<Polyline>) {
        if let Some(last) = self
            .last
            .take()
            .filter(|last| self.kept.last() != Some(last))
        {
            self.kept.push(last);
        }
        if self.kept.len() >= 2 {
            runs.push(std::mem::take(&mut self.kept));
        } else {
            self.kept.clear();
        }
        self.index = 0;
    }
}

#[cfg(test)]
#[path = "orbit_scene_tests.rs"]
mod tests;
