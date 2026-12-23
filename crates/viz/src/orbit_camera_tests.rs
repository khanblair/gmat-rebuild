//! Projection, hidden-line rule, camera limits and the fit, checked against hand-worked values.
//!
//! The reference view is 100 by 100 pixels, extent 1, zoom 1, so the focal
//! length is 0.45 * 100 * 1 * 3 = 135 pixels and the camera distance is 4.
//! A point at depth 4 therefore moves 135 / 4 = 33.75 pixels per data unit.

use std::f32::consts::{FRAC_PI_2, TAU};

use super::*;

const W: f32 = 100.0;
const H: f32 = 100.0;
const EPS: f32 = 1e-3;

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

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < EPS
}

fn project(camera: &OrbitCamera, p: [f32; 3], body: f32) -> Projected {
    camera
        .project(p, W, H, body)
        .expect("point in front of the camera")
}

#[test]
fn origin_projects_to_the_middle_of_the_view() {
    let p = project(&level(), [0.0; 3], 0.0);
    assert!(near(p.x, 50.0) && near(p.y, 50.0), "{p:?}");
    assert!(near(p.toward, 0.0));
}

#[test]
fn x_axis_point_moves_right_by_the_hand_worked_amount() {
    // (1, 0, 0) at depth 4: 50 + 135 / 4 = 83.75.
    let p = project(&level(), [1.0, 0.0, 0.0], 0.0);
    assert!(near(p.x, 83.75), "{p:?}");
    assert!(near(p.y, 50.0), "{p:?}");
}

#[test]
fn z_axis_point_moves_up_the_screen() {
    // (0, 0, 1) at depth 4: y = 50 - 33.75 = 16.25 (screen y grows downwards).
    let p = project(&level(), [0.0, 0.0, 1.0], 0.0);
    assert!(near(p.x, 50.0), "{p:?}");
    assert!(near(p.y, 16.25), "{p:?}");
    assert!(!p.hidden);
}

#[test]
fn zoom_scales_the_offset() {
    let mut camera = level();
    camera.zoom = 2.0;
    // 50 + 2 * 33.75 = 117.5.
    let p = project(&camera, [1.0, 0.0, 0.0], 0.0);
    assert!(near(p.x, 117.5), "{p:?}");
}

#[test]
fn pan_moves_the_scene_by_its_share_of_half_the_view() {
    let mut camera = level();
    camera.pan = [0.5, 0.0];
    // Half of 50 pixels to the right: the origin moves from 50 to 75.
    let p = project(&camera, [0.0; 3], 0.0);
    assert!(near(p.x, 75.0) && near(p.y, 50.0), "{p:?}");
}

#[test]
fn point_on_the_far_side_is_behind_the_camera_depth_limit() {
    // Pitched 90 degrees, the z axis points at the camera. A point 5 units up
    // the z axis has depth 4 - 5 = -1, which is past the camera.
    let mut camera = level();
    camera.pitch = FRAC_PI_2;
    assert!(camera.project([0.0, 0.0, 5.0], W, H, 0.0).is_none());
}

#[test]
fn quarter_turn_of_yaw_swings_a_point_round() {
    // yaw = 90 degrees sends (0, 1, 0) to x = -1 on screen, depth 4: 50 - 33.75.
    let mut camera = level();
    camera.yaw = FRAC_PI_2;
    let p = project(&camera, [0.0, 1.0, 0.0], 0.0);
    assert!(near(p.x, 16.25), "{p:?}");
    assert!(near(p.toward, 0.0));
}

#[test]
fn quarter_turn_of_pitch_shows_the_y_axis_on_screen() {
    // pitch = 90 degrees looks down on the orbit plane: (0, 1, 0) moves up the screen.
    let mut camera = level();
    camera.pitch = FRAC_PI_2;
    let p = project(&camera, [0.0, 1.0, 0.0], 0.0);
    assert!(near(p.x, 50.0) && near(p.y, 16.25), "{p:?}");
    assert!(!p.hidden);
}

#[test]
fn point_behind_the_body_centre_inside_the_disc_is_hidden() {
    // (0, 1, 0) has toward = -1 and screen offset 0, inside a body of radius 0.5.
    let p = project(&level(), [0.0, 1.0, 0.0], 0.5);
    assert!(near(p.toward, -1.0), "{p:?}");
    assert!(p.hidden, "{p:?}");
}

#[test]
fn point_behind_the_body_outside_the_disc_stays_visible() {
    // (1, 1, 0): toward -1, screen offset x = 1 which is outside a body of radius 0.5.
    let p = project(&level(), [1.0, 1.0, 0.0], 0.5);
    assert!(!p.hidden, "{p:?}");
    // depth 5: x = 50 + 135 / 5 = 77.
    assert!(near(p.x, 77.0), "{p:?}");
}

#[test]
fn point_in_front_of_the_body_centre_is_visible_even_inside_the_disc() {
    // (0, -1, 0) has toward +1, so it is on the camera side of the body.
    let p = project(&level(), [0.0, -1.0, 0.0], 0.5);
    assert!(!p.hidden, "{p:?}");
}

#[test]
fn zero_body_hides_nothing() {
    let p = project(&level(), [0.0, 1.0, 0.0], 0.0);
    assert!(!p.hidden);
}

#[test]
fn body_pixel_radius_follows_the_centre_scale() {
    // Body radius 1 at depth 4: the limb is seen at 135 / sqrt(16 - 1) pixels.
    let camera = level();
    assert!(near(
        camera.body_pixel_radius(W, H, 1.0),
        135.0 / 15f32.sqrt()
    ));
}

#[test]
fn body_disc_reaches_the_limb_of_a_near_sphere() {
    // Radius 2 at depth 4 covers a half angle of 30 degrees, not 2 over 4.
    let camera = level();
    assert!(near(
        camera.body_pixel_radius(W, H, 2.0),
        135.0 * 30f32.to_radians().tan()
    ));
}

#[test]
fn body_disc_uses_body_depth_when_target_is_displaced() {
    let mut camera = level();
    camera.frame = Some(ViewFrame {
        basis: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        target: [0.0, -2.0, 0.0],
    });
    // The body is 2 units behind the target, hence 6 units from the eye.
    assert!(near(
        camera.body_pixel_radius(W, H, 1.0),
        135.0 / 35f32.sqrt()
    ));
}

#[test]
fn displaced_body_occludes_at_its_projected_disc() {
    let mut camera = level();
    camera.frame = Some(ViewFrame {
        basis: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        target: [2.0, -2.0, 0.0],
    });
    // This point is outside the body's radius in world X, but projects inside its disc.
    assert!(project(&camera, [-1.1, 1.0, 0.0], 1.0).hidden);
}

#[test]
fn fit_sets_the_extent_and_resets_zoom_and_pan() {
    let mut camera = level();
    camera.zoom = 3.0;
    camera.pan = [0.2, -0.1];
    camera.fit(10.0);
    assert!(near(camera.extent, 10.0));
    assert!(near(camera.zoom, 1.0));
    assert_eq!(camera.pan, [0.0, 0.0]);
}

#[test]
fn fit_treats_a_bad_radius_as_one() {
    let mut camera = level();
    camera.fit(f64::NAN);
    assert!(near(camera.extent, 1.0));
    camera.fit(0.0);
    assert!(near(camera.extent, 1.0));
}

#[test]
fn fitted_points_stay_on_screen_at_every_angle() {
    // Every point on a sphere of radius `extent`, at many angles, must land inside the view.
    let mut camera = OrbitCamera::default();
    camera.fit(10.0);
    let (w, h) = (200.0, 120.0);
    let sphere = sphere_points(10.0);
    let mut worst = 0.0_f32;
    for yaw_step in 0..24 {
        for pitch_step in -6..=6 {
            camera.yaw = yaw_step as f32 * TAU / 24.0;
            camera.pitch = pitch_step as f32 * 0.22;
            for &p in &sphere {
                let q = camera
                    .project(p, w, h, 0.0)
                    .expect("fitted point is in front");
                assert!(q.x >= 0.0 && q.x <= w && q.y >= 0.0 && q.y <= h, "{q:?}");
                worst = worst.max((q.x - w / 2.0).abs() / (w / 2.0));
            }
        }
    }
    assert!(worst <= 1.0);
}

/// Points spread over a sphere of `radius`, from pole to pole and all round.
fn sphere_points(radius: f32) -> Vec<[f32; 3]> {
    (-4..=4)
        .flat_map(|lat| (0..16).map(move |lon| (lat as f32 * 0.2, lon as f32 * TAU / 16.0)))
        .map(|(latitude, longitude)| {
            [
                radius * latitude.cos() * longitude.cos(),
                radius * latitude.cos() * longitude.sin(),
                radius * latitude.sin(),
            ]
        })
        .collect()
}

#[test]
fn rotate_is_limited_in_pitch_and_wraps_yaw() {
    let mut camera = level();
    camera.rotate(10.0 * TAU + 0.5, 10.0);
    assert!(near(camera.pitch, PITCH_LIMIT));
    assert!(camera.yaw >= 0.0 && camera.yaw < TAU);
    camera.rotate(0.0, -100.0);
    assert!(near(camera.pitch, -PITCH_LIMIT));
}

#[test]
fn zoom_is_limited_at_both_ends() {
    let mut camera = level();
    camera.zoom_by(1.0e6);
    assert!(near(camera.zoom, MAX_ZOOM));
    camera.zoom_by(1.0e-9);
    assert!(near(camera.zoom, MIN_ZOOM));
}

#[test]
fn pan_is_limited_on_each_axis() {
    let mut camera = level();
    camera.pan_by(100.0, -100.0);
    assert!(near(camera.pan[0], PAN_LIMIT));
    assert!(near(camera.pan[1], -PAN_LIMIT));
}

#[test]
fn reset_view_returns_the_default_angles_and_keeps_the_extent() {
    let mut camera = level();
    camera.fit(5.0);
    camera.rotate(1.0, 0.4);
    camera.zoom_by(3.0);
    camera.pan_by(0.3, 0.3);
    camera.reset();
    assert!(near(camera.yaw, DEFAULT_YAW));
    assert!(near(camera.pitch, DEFAULT_PITCH));
    assert!(near(camera.zoom, 1.0));
    assert_eq!(camera.pan, [0.0, 0.0]);
    assert!(near(camera.extent, 5.0));
}
