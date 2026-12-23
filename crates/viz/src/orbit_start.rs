//! Where an orbit view starts: the camera the script sets, turned into the angles and frame the
//! 3D view uses. A camera that cannot be used (a value that is not finite, the eye on the
//! target, or an up vector along the view) gives None, so the view keeps the automatic fit.
//!
//! The math is in f64. The camera's eye direction, seen from the target, gives the yaw and
//! pitch. The frame has its z axis along the script's up, and it is left out when that up is Z
//! and the target is the origin, so the turntable and its body texture stay as they were.

use engine_protocol::ViewCamera;

use crate::{
    orbit_camera::{OrbitCamera, ViewFrame},
    orbit_state::OrbitPlotState,
};

/// Smallest length, in data units or as a unit cross product, that counts as a real vector.
const EPSILON: f64 = 1e-9;

type Vec3 = [f64; 3];

/// The camera the script sets for the plot in `state`, or None when it sets none or it cannot be used.
pub fn start_camera(state: &OrbitPlotState) -> Option<OrbitCamera> {
    let camera = state.model()?.borrow().view().camera?;
    from_script(camera)
}

/// The camera for a script camera, in the plot's frame.
pub fn from_script(camera: ViewCamera) -> Option<OrbitCamera> {
    let (eye, target, up) = (camera.eye, camera.target, camera.up);
    if ![eye, target, up].iter().flatten().all(|v| v.is_finite()) {
        return None;
    }
    let to_eye = sub(eye, target);
    let distance = length(to_eye);
    let up_length = length(up);
    if !distance.is_finite()
        || !(distance as f32).is_finite()
        || !up_length.is_finite()
        || distance <= EPSILON
        || up_length <= EPSILON
    {
        return None;
    }
    let eye_dir = scale(to_eye, 1.0 / distance);
    let up_dir = scale(up, 1.0 / up_length);
    // An up along the view leaves the screen's roll undefined.
    if length(cross(eye_dir, up_dir)) <= EPSILON {
        return None;
    }
    let turntable = is_z(up_dir) && is_origin(target);
    let basis = if is_z(up_dir) {
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
    } else {
        basis_with_up(up_dir)
    };
    let seen = mat_vec(&basis, eye_dir);
    let pitch = seen[2].clamp(-1.0, 1.0).asin();
    let yaw = (-seen[0]).atan2(-seen[1]);
    let frame = (!turntable).then(|| ViewFrame {
        basis: basis.map(to_f32),
        target: to_f32(target),
    });
    let mut start = OrbitCamera {
        yaw: yaw as f32,
        pitch: pitch as f32,
        frame,
        distance: Some(distance as f32),
        ..OrbitCamera::default()
    };
    start.clamp();
    Some(start)
}

/// Rows of a right-handed basis whose z row is `up`. The x and y rows are any pair that
/// completes it, so the frame has no preferred spin about `up`.
fn basis_with_up(up: Vec3) -> [Vec3; 3] {
    let reference = if up[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let x = normalise(cross(reference, up));
    let y = cross(up, x);
    [x, y, up]
}

fn mat_vec(rows: &[Vec3; 3], v: Vec3) -> Vec3 {
    rows.map(|row| dot(row, v))
}

fn is_z(v: Vec3) -> bool {
    v[0].abs() <= EPSILON && v[1].abs() <= EPSILON && (v[2] - 1.0).abs() <= EPSILON
}

fn is_origin(v: Vec3) -> bool {
    v.iter().all(|c| c.abs() <= EPSILON)
}

fn to_f32(v: Vec3) -> [f32; 3] {
    v.map(|c| c as f32)
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: Vec3, k: f64) -> Vec3 {
    a.map(|c| c * k)
}

fn normalise(a: Vec3) -> Vec3 {
    scale(a, 1.0 / length(a))
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}

#[cfg(test)]
#[path = "orbit_start_tests.rs"]
mod tests;
