use std::f32::consts::{FRAC_PI_2, PI};

use image::{Rgba, RgbaImage};

use super::*;
use crate::orbit_camera::OrbitCamera;
use crate::texture::equirectangular_texel;

/// Latitude and longitude of the body point under disc point (`u`, `v`).
fn lat_lon_of(u: f32, v: f32, yaw: f32, pitch: f32) -> (f64, f64) {
    lat_lon_deg(
        Orientation::new(yaw, pitch)
            .point(u, v)
            .expect("point is inside the disc"),
    )
}

#[test]
fn centre_pixel_is_the_point_facing_the_camera_at_the_centre_of_the_screen() {
    let camera = OrbitCamera::default();
    let point = Orientation::new(camera.yaw, camera.pitch)
        .point(0.0, 0.0)
        .expect("centre is inside the disc");
    let seen = camera
        .project(point, 200.0, 200.0, 1.0)
        .expect("centre is in front of the camera");
    assert!((seen.toward - 1.0).abs() < 1e-4);
    assert!((seen.x - 100.0).abs() < 1e-3);
    assert!((seen.y - 100.0).abs() < 1e-3);
}

#[test]
fn disc_points_project_back_to_their_screen_position_for_turned_cameras() {
    let angles = [(0.6_f32, 0.5_f32), (PI / 2.0, 0.0), (-1.2, -0.7)];
    let discs = [(0.5_f32, 0.3_f32), (-0.4, 0.6), (0.0, -0.8), (0.9, 0.1)];
    for (yaw, pitch) in angles {
        let camera = OrbitCamera {
            yaw,
            pitch,
            ..OrbitCamera::default()
        };
        for (u, v) in discs {
            let point = Orientation::new(yaw, pitch)
                .point(u, v)
                .expect("point is inside the disc");
            let seen = camera
                .project(point, 200.0, 200.0, 1.0)
                .expect("point is in front of the camera");
            let sx = seen.x - 100.0;
            let sy = 100.0 - seen.y;
            // Same direction on screen as (u, v), and the depth towards the camera.
            assert!(
                (sx * v - sy * u).abs() < 1e-2,
                "direction at yaw {yaw}, pitch {pitch}"
            );
            assert!(sx * u >= 0.0 && sy * v >= 0.0);
            let toward = (1.0 - u * u - v * v).sqrt();
            assert!((seen.toward - toward).abs() < 1e-4);
        }
    }
}

#[test]
fn the_limb_is_the_edge_of_the_sphere_and_outside_the_disc_is_none() {
    let point = Orientation::new(0.6, 0.5)
        .point(1.0, 0.0)
        .expect("edge is inside the disc");
    let length = point.iter().map(|c| c * c).sum::<f32>().sqrt();
    assert!((length - 1.0).abs() < 1e-5);
    assert!(Orientation::new(0.0, 0.0).point(1.01, 0.0).is_none());
    assert!(Orientation::new(0.0, 0.0).point(f32::NAN, 0.0).is_none());
    assert!(limb_shade(1.0, 0.0) < limb_shade(0.0, 0.0));
    assert!((limb_shade(0.0, 0.0) - 1.0).abs() < 1e-6);
}

#[test]
fn a_pole_sits_at_the_centre_when_the_camera_looks_straight_down_on_it() {
    let (north, _) = lat_lon_of(0.0, 0.0, 0.0, FRAC_PI_2);
    assert!((north - 90.0).abs() < 1e-3);
    let (south, _) = lat_lon_of(0.0, 0.0, 0.0, -FRAC_PI_2);
    assert!((south + 90.0).abs() < 1e-3);
}

#[test]
fn the_date_line_maps_to_opposite_texture_edges_on_either_side() {
    let (width, height) = (360, 180);
    // Just west of the line, at longitude about -180, and just east, at about +180.
    let (west_lat, west_lon) = lat_lon_deg([-1.0, -1e-4, 0.0]);
    let (east_lat, east_lon) = lat_lon_deg([-1.0, 1e-4, 0.0]);
    assert!(west_lon < -179.0 && east_lon > 179.0);
    let (west_x, _) =
        equirectangular_texel(west_lat, west_lon, width, height).expect("west point maps");
    let (east_x, _) =
        equirectangular_texel(east_lat, east_lon, width, height).expect("east point maps");
    assert_eq!(west_x, 0);
    assert_eq!(east_x, width - 1);
}

#[test]
fn a_rotated_camera_sees_another_longitude_at_its_centre() {
    let (lat, lon) = lat_lon_of(0.0, 0.0, PI / 2.0, 0.0);
    assert!(lat.abs() < 1e-3);
    assert!((lon.abs() - 180.0).abs() < 1e-3);
    let (_, lon) = lat_lon_of(0.0, 0.0, -PI / 2.0, 0.0);
    assert!(lon.abs() < 1e-3);
    let (_, lon) = lat_lon_of(0.0, 0.0, 0.0, 0.0);
    assert!((lon + 90.0).abs() < 1e-3);
}

#[test]
fn disc_side_rounds_up_by_the_step_and_is_capped() {
    assert_eq!(disc_side(0.0), 64);
    assert_eq!(disc_side(64.0), 64);
    assert_eq!(disc_side(65.0), 128);
    assert_eq!(disc_side(10_000.0), DISC_MAX_SIDE);
    assert_eq!(disc_side(f32::NAN), 64);
}

#[test]
fn a_uniform_texture_renders_a_disc_with_transparent_corners() {
    let texture = RgbaImage::from_pixel(8, 4, Rgba([200, 100, 50, 255]));
    let side = 64;
    let pixels = render_disc(&texture, 0.6, 0.5, side);
    assert_eq!(pixels.len(), 64 * 64 * 4);
    let at = |row: usize, col: usize| {
        let i = (row * 64 + col) * 4;
        &pixels[i..i + 4]
    };
    assert_eq!(at(0, 0)[3], 0);
    let centre = at(32, 32);
    assert_eq!(centre[3], 255);
    // Stored as blue, green, red. The centre is at full brightness, so the colours hold.
    assert!((i32::from(centre[0]) - 50).abs() <= 1);
    assert!((i32::from(centre[1]) - 100).abs() <= 1);
    assert!((i32::from(centre[2]) - 200).abs() <= 1);
}
