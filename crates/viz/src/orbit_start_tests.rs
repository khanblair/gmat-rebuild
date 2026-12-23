//! The start camera from a script camera: eye direction, frame, the target at the centre of
//! the view, and the fallbacks for a camera that cannot be used.

use super::*;

const W: f32 = 100.0;
const H: f32 = 100.0;
const EPS: f32 = 1e-3;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < EPS
}

fn camera(eye: [f64; 3], target: [f64; 3], up: [f64; 3]) -> ViewCamera {
    ViewCamera { eye, target, up }
}

/// The start camera for a usable script camera, fitted to a radius of 10.
fn fitted(view: ViewCamera) -> OrbitCamera {
    let mut start = from_script(view).expect("usable camera");
    start.fit(10.0);
    start
}

#[test]
fn a_camera_looking_down_the_z_axis_with_up_y_puts_a_point_on_y_above_the_centre() {
    // Eye on the +Z axis, looking at the origin, with +Y up.
    let start = fitted(camera([0.0, 0.0, 5.0], [0.0; 3], [0.0, 1.0, 0.0]));
    let p = start
        .project([0.0, 1.0, 0.0], W, H, 0.0)
        .expect("point in front of the camera");
    assert!(near(p.x, W / 2.0), "{p:?}");
    assert!(p.y < H / 2.0, "{p:?}");
}

#[test]
fn the_target_is_the_centre_of_the_view() {
    let start = fitted(camera([0.0, 0.0, 10.0], [1.0, 2.0, 0.5], [0.0, 0.0, 1.0]));
    let p = start
        .project([1.0, 2.0, 0.5], W, H, 0.0)
        .expect("target in front of the camera");
    assert!(near(p.x, W / 2.0) && near(p.y, H / 2.0), "{p:?}");
}

#[test]
fn script_eye_distance_controls_zoom_after_fit() {
    let near_eye = fitted(camera([0.0, -30_000.0, 0.0], [0.0; 3], [0.0, 0.0, 1.0]));
    let far_eye = fitted(camera([0.0, -300_000.0, 0.0], [0.0; 3], [0.0, 0.0, 1.0]));
    let point = [1_000.0, 0.0, 0.0];
    let near_offset = near_eye.project(point, W, H, 0.0).unwrap().x - W / 2.0;
    let far_offset = far_eye.project(point, W, H, 0.0).unwrap().x - W / 2.0;
    assert!(near_offset > far_offset * 5.0);
}

#[test]
fn a_turntable_camera_keeps_no_frame_and_reads_its_angles_from_the_eye() {
    // Eye on the -Y axis, up Z, target at the origin: yaw 0 and pitch 0, with no frame.
    let start = fitted(camera([0.0, -4.0, 0.0], [0.0; 3], [0.0, 0.0, 1.0]));
    assert!(start.frame.is_none());
    assert!(near(start.yaw, 0.0) && near(start.pitch, 0.0), "{start:?}");
}

#[test]
fn an_up_that_is_not_z_gives_a_frame() {
    let start = fitted(camera([0.0, 0.0, 5.0], [0.0; 3], [0.0, 1.0, 0.0]));
    assert!(start.frame.is_some());
}

#[test]
fn an_eye_on_the_target_falls_back() {
    assert!(from_script(camera([1.0, 2.0, 3.0], [1.0, 2.0, 3.0], [0.0, 0.0, 1.0])).is_none());
}

#[test]
fn an_up_along_the_view_falls_back() {
    // Looking down the Z axis with up Z: the screen roll is undefined.
    assert!(from_script(camera([0.0, 0.0, 5.0], [0.0; 3], [0.0, 0.0, 1.0])).is_none());
    // Looking down the X axis with up X.
    assert!(from_script(camera([5.0, 0.0, 0.0], [0.0; 3], [1.0, 0.0, 0.0])).is_none());
}

#[test]
fn a_zero_up_falls_back() {
    assert!(from_script(camera([0.0, 0.0, 5.0], [0.0; 3], [0.0; 3])).is_none());
}

#[test]
fn values_that_are_not_finite_fall_back() {
    assert!(from_script(camera([f64::NAN, 0.0, 5.0], [0.0; 3], [0.0, 1.0, 0.0])).is_none());
    let infinite_target = camera([0.0, 0.0, 5.0], [f64::INFINITY, 0.0, 0.0], [0.0, 1.0, 0.0]);
    assert!(from_script(infinite_target).is_none());
    assert!(from_script(camera([0.0, 0.0, 5.0], [0.0; 3], [0.0, f64::NAN, 1.0])).is_none());
}
