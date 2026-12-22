//! Unit tests for series styles.

use std::collections::HashSet;

use super::{SERIES, series};

#[test]
fn series_colors_match_the_theme_file() {
    let theme = ui::theme::THEME_JSON.to_ascii_uppercase();
    for style in SERIES {
        for hex in [style.light, style.dark] {
            let text = format!("#{hex:06X}");
            assert!(theme.contains(&text), "{text} missing from app.json");
        }
    }
}

#[test]
fn each_series_differs_by_marker_and_dash_as_well_as_color() {
    let markers: HashSet<_> = SERIES.iter().map(|s| s.marker).collect();
    assert_eq!(markers.len(), SERIES.len());
    let dashes: HashSet<Vec<u32>> = SERIES
        .iter()
        .map(|s| s.dash.iter().map(|d| *d as u32).collect())
        .collect();
    assert_eq!(dashes.len(), SERIES.len());
    let colors: HashSet<u32> = SERIES.iter().map(|s| s.light).collect();
    assert_eq!(colors.len(), SERIES.len());
}

#[test]
fn curves_past_the_fifth_reuse_styles_in_turn() {
    assert_eq!(series(5), series(0));
    assert_eq!(series(7), series(2));
}

#[test]
fn solid_series_has_no_dash_pixels() {
    assert!(series(0).dash_pixels().is_none());
    assert_eq!(series(1).dash_pixels().map(|d| d.len()), Some(2));
}
