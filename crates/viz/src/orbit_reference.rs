//! Reference lines of the orbit view: the axes, the XY plane, the ecliptic plane and the
//! Sun line. Each is drawn only when the script switches it on.
//!
//! The planes and axes are centred on the origin of the plot's frame, and their half size is
//! the camera's fit extent. The ecliptic plane is the plane of the Sun's positions, which
//! lie in it for an Earth-centred view, so it needs two Sun rows that are not in one line.
//! The Sun line runs from the origin towards the Sun, at the fit extent. Without Sun rows
//! there is no ecliptic plane and no Sun line. The plane and the Sun are not drawn from the
//! Sun's velocity, because the rows hold positions only.

use crate::orbit_camera::Projected;
use crate::orbit_model::OrbitPlotModel;
use crate::orbit_scene::Polyline;
use crate::playback::shows;

/// Samples along one straight line, so the part behind the body can be cut out.
const LINE_SAMPLES: usize = 32;
/// Two Sun positions count as not in one line when their cross product is this share of
/// the product of their lengths.
const NON_PARALLEL: f32 = 1e-4;

/// What a reference line shows. Each kind has its own dash, so the kinds differ by more than colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceKind {
    Axis,
    XyPlane,
    Ecliptic,
    SunLine,
}

impl ReferenceKind {
    /// Dash lengths in pixels, alternating on and off. Empty for a solid line.
    pub fn dash(self) -> &'static [f32] {
        match self {
            Self::Axis => &[],
            Self::XyPlane => &[8.0, 4.0],
            Self::Ecliptic => &[2.0, 3.0],
            Self::SunLine => &[14.0, 4.0, 2.0, 4.0],
        }
    }
}

/// One reference line: a run of visible points, in pixels from the top left of the view.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceLine {
    pub kind: ReferenceKind,
    pub run: Polyline,
}

/// The reference lines for the switches the model's view has on. `extent` is the half size
/// of the planes and axes, in data units, and `project` maps a point of the plot's frame to the
/// view, or None when it is at or past the camera. Only the Sun line follows the cursor.
pub fn reference_lines(
    model: &OrbitPlotModel,
    cursor: Option<f64>,
    extent: f32,
    project: impl Fn([f32; 3]) -> Option<Projected>,
) -> Vec<ReferenceLine> {
    let switches = model.view();
    let mut lines = Vec::new();
    if switches.axes {
        for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
            let end = scale(axis, extent);
            push_line(
                &mut lines,
                ReferenceKind::Axis,
                scale(axis, -extent),
                end,
                &project,
            );
        }
    }
    if switches.xy_plane {
        let corners = square([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], extent);
        push_polygon(&mut lines, ReferenceKind::XyPlane, &corners, &project);
    }
    let sun = sun_positions(model);
    if switches.ecliptic_plane
        && let Some(normal) = ecliptic_normal(&sun)
    {
        let (u, v) = basis(normal);
        let corners = square(u, v, extent);
        push_polygon(&mut lines, ReferenceKind::Ecliptic, &corners, &project);
    }
    if switches.sun_line
        && let Some(direction) = sun_direction(model, cursor)
    {
        let tip = scale(direction, extent);
        push_line(&mut lines, ReferenceKind::SunLine, [0.0; 3], tip, &project);
    }
    lines
}

/// Positions of the Sun, in row order, from the object named "Sun" in the model. Empty when
/// the view does not follow the Sun.
fn sun_positions(model: &OrbitPlotModel) -> Vec<[f32; 3]> {
    let Some(sun) = model.objects().iter().position(|name| name == "Sun") else {
        return Vec::new();
    };
    model
        .rows()
        .iter()
        .filter(|row| row.object == sun && row.position_is_finite())
        .map(|row| row.position.map(|v| v as f32))
        .collect()
}

/// The unit normal of the plane through the origin and the Sun's positions: the first
/// position and the first one not in its line. None when there is no such pair.
fn ecliptic_normal(sun: &[[f32; 3]]) -> Option<[f32; 3]> {
    let first = *sun.iter().find(|p| norm(**p) > 0.0)?;
    let first_length = norm(first);
    sun.iter()
        .filter_map(|&other| {
            let c = cross(first, other);
            (norm(c) > NON_PARALLEL * first_length * norm(other)).then_some(c)
        })
        .find_map(unit)
}

/// The unit direction from the origin to the Sun at the cursor's time: the last Sun position
/// at or before the cursor. None when there is none, or it is at the origin.
fn sun_direction(model: &OrbitPlotModel, cursor: Option<f64>) -> Option<[f32; 3]> {
    let sun = model.objects().iter().position(|name| name == "Sun")?;
    let row =
        model.rows().iter().rev().find(|row| {
            row.object == sun && row.position_is_finite() && shows(cursor, row.key())
        })?;
    unit(row.position.map(|v| v as f32))
}

/// Two unit vectors that, with `normal`, make a right-handed frame: they span the plane.
fn basis(normal: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let helper = if normal[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = unit(cross(normal, helper)).unwrap_or([1.0, 0.0, 0.0]);
    (u, cross(normal, u))
}

/// Corners of a square of half side `half`, centred on the origin, in the plane of `u` and `v`.
fn square(u: [f32; 3], v: [f32; 3], half: f32) -> [[f32; 3]; 4] {
    let (u, v) = (scale(u, half), scale(v, half));
    [
        sum(scale(u, -1.0), scale(v, -1.0)),
        sum(u, scale(v, -1.0)),
        sum(u, v),
        sum(scale(u, -1.0), v),
    ]
}

/// Adds the four edges of a closed square as separate lines.
fn push_polygon(
    lines: &mut Vec<ReferenceLine>,
    kind: ReferenceKind,
    corners: &[[f32; 3]; 4],
    project: &impl Fn([f32; 3]) -> Option<Projected>,
) {
    for index in 0..corners.len() {
        let next = (index + 1) % corners.len();
        push_line(lines, kind, corners[index], corners[next], project);
    }
}

/// Adds the visible parts of the segment from `start` to `end`. A hidden sample ends a run.
fn push_line(
    lines: &mut Vec<ReferenceLine>,
    kind: ReferenceKind,
    start: [f32; 3],
    end: [f32; 3],
    project: &impl Fn([f32; 3]) -> Option<Projected>,
) {
    let mut run = Polyline::new();
    for step in 0..=LINE_SAMPLES {
        let t = step as f32 / LINE_SAMPLES as f32;
        let point = sum(start, scale(sub(end, start), t));
        match project(point) {
            Some(p) if !p.hidden => run.push((p.x, p.y)),
            _ => flush(lines, kind, &mut run),
        }
    }
    flush(lines, kind, &mut run);
}

fn flush(lines: &mut Vec<ReferenceLine>, kind: ReferenceKind, run: &mut Polyline) {
    if run.len() >= 2 {
        lines.push(ReferenceLine {
            kind,
            run: std::mem::take(run),
        });
    } else {
        run.clear();
    }
}

fn sum(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: [f32; 3]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// The unit vector of `a`, or None when `a` is zero or not finite.
fn unit(a: [f32; 3]) -> Option<[f32; 3]> {
    let length = norm(a);
    (length.is_finite() && length > 0.0).then(|| scale(a, 1.0 / length))
}

#[cfg(test)]
#[path = "orbit_reference_tests.rs"]
mod tests;
