//! Scene plan for the ground track: the grid, the trails and the station markers,
//! in pixels from the top left of the map.
//!
//! The plan holds no GPUI types, so its shape and its cost can be tested. Each
//! frame visits every row once, then keeps at most about `TRAIL_VERTEX_BUDGET`
//! trail vertices, however many rows there are. A track is cut where it leaves
//! a non-finite value or crosses the date line, so no line runs across the map.

use crate::ground_model::{GroundStation, GroundTrackModel};
use crate::playback::shows;

/// Vertices kept across all trails in one frame, before the last point of each run.
pub const TRAIL_VERTEX_BUDGET: usize = 20_000;
/// Latitudes of the parallels, in degrees. The two poles are the top and bottom edges.
const PARALLELS_DEG: [f64; 7] = [-90.0, -60.0, -30.0, 0.0, 30.0, 60.0, 90.0];
/// Longitude step of the meridians, in degrees, from -180 to 180 inclusive.
const MERIDIAN_STEP_DEG: f64 = 30.0;

/// A run of connected points, in pixels.
pub type Polyline = Vec<(f32, f32)>;

/// One object's track: runs of points, and a marker at its latest point.
#[derive(Debug, Clone, PartialEq)]
pub struct Trail {
    pub object: usize,
    pub runs: Vec<Polyline>,
    pub marker: Option<(f32, f32)>,
}

/// Everything the map draws in one frame, besides the image and the labels.
#[derive(Debug, Clone, PartialEq)]
pub struct ScenePlan {
    pub grid: Vec<Polyline>,
    pub trails: Vec<Trail>,
    /// Centre of each station that has a finite position, in pixels.
    pub stations: Vec<(f32, f32)>,
}

/// Cost counts, used by the tests that bound the work per frame.
#[cfg(test)]
impl ScenePlan {
    /// Vertices across the grid and all trail runs.
    pub fn vertex_count(&self) -> usize {
        let grid: usize = self.grid.iter().map(Vec::len).sum();
        let trails: usize = self
            .trails
            .iter()
            .flat_map(|trail| trail.runs.iter())
            .map(Vec::len)
            .sum();
        grid + trails
    }

    /// Paths and markers to draw, besides the image.
    pub fn primitive_count(&self) -> usize {
        let runs: usize = self.trails.iter().map(|trail| trail.runs.len()).sum();
        let markers = self.trails.iter().filter(|t| t.marker.is_some()).count();
        self.grid.len() + runs + markers + self.stations.len()
    }
}

/// Builds the plan for a map `width` by `height` pixels. Every row is drawn.
/// The view calls `build_plan_at`; this form is for the tests.
#[cfg(test)]
pub fn build_plan(
    model: &GroundTrackModel,
    stations: &[GroundStation],
    width: f32,
    height: f32,
) -> ScenePlan {
    build_plan_at(model, stations, width, height, None)
}

/// As `build_plan`, but each trail stops at the last row at or before `cursor`, and
/// its marker sits there. Rows are matched by epoch order. With no cursor, every row is drawn.
pub fn build_plan_at(
    model: &GroundTrackModel,
    stations: &[GroundStation],
    width: f32,
    height: f32,
    cursor: Option<f64>,
) -> ScenePlan {
    ScenePlan {
        grid: grid_lines(width, height),
        trails: trails(model, width, height, cursor),
        stations: stations
            .iter()
            .filter(|s| s.latitude_deg.is_finite() && s.longitude_deg.is_finite())
            .map(|s| project(s.latitude_deg, s.longitude_deg, width, height))
            .collect(),
    }
}

/// Equirectangular projection: longitude -180 at the left edge, latitude 90 at the top.
pub fn project(latitude_deg: f64, longitude_deg: f64, width: f32, height: f32) -> (f32, f32) {
    let x = (longitude_deg + 180.0) / 360.0 * f64::from(width);
    let y = (90.0 - latitude_deg) / 180.0 * f64::from(height);
    (x as f32, y as f32)
}

/// Straight parallels and meridians across the whole map.
fn grid_lines(width: f32, height: f32) -> Vec<Polyline> {
    let parallels = PARALLELS_DEG.iter().map(|&lat| {
        let (_, y) = project(lat, 0.0, width, height);
        vec![(0.0, y), (width, y)]
    });
    let steps = (360.0 / MERIDIAN_STEP_DEG) as usize;
    let meridians = (0..=steps).map(|step| {
        let longitude = -180.0 + step as f64 * MERIDIAN_STEP_DEG;
        let (x, _) = project(0.0, longitude, width, height);
        vec![(x, 0.0), (x, height)]
    });
    parallels.chain(meridians).collect()
}

/// One trail per object. Non-finite rows and date-line crossings end a run. When there
/// are more rows than the budget, every `stride`-th row of a run is kept, and the last
/// row of each run always is.
fn trails(model: &GroundTrackModel, width: f32, height: f32, cursor: Option<f64>) -> Vec<Trail> {
    let rows = model.rows();
    let stride = rows.len().div_ceil(TRAIL_VERTEX_BUDGET).max(1);
    let mut trails: Vec<Trail> = (0..model.objects().len())
        .map(|object| Trail {
            object,
            runs: Vec::new(),
            marker: None,
        })
        .collect();
    let mut states: Vec<RunState> = vec![RunState::default(); trails.len()];
    for row in rows {
        if !shows(cursor, row.key()) {
            continue;
        }
        let state = &mut states[row.object];
        let runs = &mut trails[row.object].runs;
        if !row.is_finite() {
            state.end_run(runs);
            state.final_point = None;
            continue;
        }
        if state.crosses_date_line(row.longitude_deg) {
            state.end_run(runs);
        }
        let point = project(row.latitude_deg, row.longitude_deg, width, height);
        if state.index.is_multiple_of(stride) {
            state.kept.push(point);
        }
        state.last = Some(point);
        state.last_longitude = Some(row.longitude_deg);
        state.index += 1;
        state.final_point = Some(point);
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
    last_longitude: Option<f64>,
    final_point: Option<(f32, f32)>,
}

impl RunState {
    /// True when a longitude is more than half a turn from the previous point, so the
    /// track has crossed the date line and must not be joined across the map.
    fn crosses_date_line(&self, longitude_deg: f64) -> bool {
        self.last_longitude
            .is_some_and(|previous| (longitude_deg - previous).abs() > 180.0)
    }

    /// Closes the current run. Its last point is always kept, so the line reaches it.
    fn end_run(&mut self, runs: &mut Vec<Polyline>) {
        if let Some(last) = self
            .last
            .take()
            .filter(|last| self.kept.last() != Some(last))
        {
            self.kept.push(last);
        }
        self.last_longitude = None;
        if self.kept.len() >= 2 {
            runs.push(std::mem::take(&mut self.kept));
        } else {
            self.kept.clear();
        }
        self.index = 0;
    }
}

#[cfg(test)]
#[path = "ground_scene_tests.rs"]
mod tests;
