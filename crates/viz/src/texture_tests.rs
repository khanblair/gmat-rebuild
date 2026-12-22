use std::path::Path;

use super::*;

#[test]
fn known_body_names_resolve_only_to_fixed_gmat_files() {
    assert_eq!(texture_filename("Earth"), Some("ModifiedBlueMarble.jpg"));
    assert_eq!(
        texture_filename("luna"),
        Some("Moon_HermesCelestiaMotherlode.jpg")
    );
    assert_eq!(
        texture_filename("not-a-body"),
        Some("GenericCelestialBody.jpg")
    );
    assert_eq!(
        texture_path_for_body(Path::new("textures"), "Mars"),
        Some(Path::new("textures/Mars_JPLCaltechUSGS.jpg").to_path_buf())
    );
}

#[test]
fn generic_body_uses_gmats_fallback_texture() {
    assert_eq!(
        texture_path_for_body(Path::new("textures"), "GenericCelestialBody"),
        Some(Path::new("textures/GenericCelestialBody.jpg").to_path_buf())
    );
}

#[test]
fn file_and_pixel_caps_reject_oversized_textures() {
    assert!(is_within_texture_limits(MAX_TEXTURE_BYTES, 8192, 2048));
    assert!(!is_within_texture_limits(MAX_TEXTURE_BYTES + 1, 1, 1));
    assert!(!is_within_texture_limits(1, MAX_TEXTURE_WIDTH + 1, 1));
    assert!(!is_within_texture_limits(1, 1, MAX_TEXTURE_HEIGHT + 1));
    assert!(!is_within_texture_limits(1, 8192, 4096));
}

#[test]
fn a_missing_or_broken_texture_falls_back_to_no_image() {
    let missing = std::env::temp_dir().join("viz-texture-does-not-exist.jpg");
    assert!(load_render_image(&missing).is_none());

    let broken = std::env::temp_dir().join("viz-texture-broken.jpg");
    std::fs::write(&broken, b"not a jpeg").expect("test file written");
    assert!(load_render_image(&broken).is_none());
}

#[test]
fn bounded_read_refuses_input_longer_than_the_limit() {
    let input = vec![7u8; 11];
    assert_eq!(
        read_bounded(input.as_slice(), 11).map(|bytes| bytes.len()),
        Some(11)
    );
    assert!(read_bounded(input.as_slice(), 10).is_none());
}

#[test]
fn body_pixels_load_a_small_png_and_refuse_a_broken_one() {
    let dir = std::env::temp_dir();
    let png = dir.join("viz-body-pixels-small.png");
    image::RgbaImage::from_pixel(4, 2, image::Rgba([9, 8, 7, 255]))
        .save(&png)
        .expect("test png written");
    let pixels = load_body_pixels(&png).expect("small png loads");
    assert_eq!(pixels.dimensions(), (4, 2));
    assert_eq!(pixels.get_pixel(0, 0).0, [9, 8, 7, 255]);

    let broken = dir.join("viz-body-pixels-broken.png");
    std::fs::write(&broken, b"not a png").expect("test file written");
    assert!(load_body_pixels(&broken).is_none());
}

#[test]
fn equirectangular_mapping_handles_date_line_and_poles() {
    assert_eq!(equirectangular_texel(90.0, -180.0, 360, 180), Some((0, 0)));
    assert_eq!(
        equirectangular_texel(-90.0, 180.0, 360, 180),
        Some((359, 179))
    );
    assert_eq!(equirectangular_texel(0.0, -180.0, 360, 180), Some((0, 90)));
    assert_eq!(equirectangular_texel(0.0, 180.0, 360, 180), Some((359, 90)));
    assert_eq!(equirectangular_texel(0.0, 0.0, 360, 180), Some((180, 90)));
    assert_eq!(equirectangular_texel(f64::NAN, 0.0, 360, 180), None);
}
