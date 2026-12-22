//! Unit tests for `ViewLayout`: the active view, open and close, and the places.

use super::{LayoutMode, Place, ViewLayout};

fn grid(layout: &ViewLayout) -> Vec<Place> {
    layout
        .places()
        .into_iter()
        .map(|place| place.expect("every view has a place when tiled"))
        .collect()
}

fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-5,
        "expected {expected}, got {actual}"
    );
}

/// Opening views fills the area with no overlap and no gap: the places add up to the area.
fn assert_tiles_the_area(layout: &ViewLayout) {
    let places = grid(layout);
    let total: f32 = places.iter().map(|place| place.width * place.height).sum();
    assert_close(total, 1.0);
    for place in &places {
        assert!(place.x >= 0.0 && place.x + place.width <= 1.0 + 1e-5);
        assert!(place.y >= 0.0 && place.y + place.height <= 1.0 + 1e-5);
    }
}

fn layout_with(count: usize) -> ViewLayout {
    let mut layout = ViewLayout::new();
    for _ in 0..count {
        layout.open();
    }
    layout
}

#[test]
fn an_empty_area_has_no_active_view_and_no_places() {
    let layout = ViewLayout::new();
    assert_eq!(layout.count(), 0);
    assert_eq!(layout.active(), None);
    assert!(layout.places().is_empty());
    assert_eq!(layout.mode(), LayoutMode::Tiled);
}

#[test]
fn opening_a_view_makes_it_active() {
    let mut layout = ViewLayout::new();
    assert_eq!(layout.open(), 0);
    assert_eq!(layout.active(), Some(0));
    assert_eq!(layout.open(), 1);
    assert_eq!(layout.active(), Some(1));
    assert_eq!(layout.count(), 2);
}

#[test]
fn one_view_fills_the_area() {
    let layout = layout_with(1);
    assert_eq!(
        grid(&layout),
        vec![Place {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0
        }]
    );
}

#[test]
fn two_views_sit_side_by_side() {
    let layout = layout_with(2);
    let places = grid(&layout);
    assert_eq!(places[0].x, 0.0);
    assert_close(places[1].x, 0.5);
    assert_close(places[0].width, 0.5);
    assert_close(places[0].height, 1.0);
    assert_tiles_the_area(&layout);
}

#[test]
fn three_views_leave_the_last_row_wider() {
    // A 2 by 2 grid: the first row has two views, the last row has one, which spans the width.
    let layout = layout_with(3);
    let places = grid(&layout);
    assert_close(places[2].x, 0.0);
    assert_close(places[2].width, 1.0);
    assert_close(places[2].y, 0.5);
    assert_tiles_the_area(&layout);
}

#[test]
fn four_and_five_views_tile_the_area() {
    for count in [4, 5, 6, 7, 9] {
        let layout = layout_with(count);
        assert_eq!(grid(&layout).len(), count);
        assert_tiles_the_area(&layout);
    }
}

#[test]
fn closing_a_view_before_the_active_one_keeps_the_active_view() {
    let mut layout = layout_with(3);
    assert!(layout.activate(2));
    assert!(layout.close(0));
    assert_eq!(layout.count(), 2);
    assert_eq!(layout.active(), Some(1));
}

#[test]
fn closing_the_active_view_activates_the_one_that_takes_its_place() {
    let mut layout = layout_with(3);
    assert!(layout.activate(1));
    assert!(layout.close(1));
    assert_eq!(layout.count(), 2);
    assert_eq!(layout.active(), Some(1));
}

#[test]
fn closing_the_last_active_view_activates_the_one_before_it() {
    let mut layout = layout_with(3);
    assert_eq!(layout.active(), Some(2));
    assert!(layout.close(2));
    assert_eq!(layout.active(), Some(1));
}

#[test]
fn closing_a_view_after_the_active_one_changes_nothing_for_it() {
    let mut layout = layout_with(3);
    assert!(layout.activate(0));
    assert!(layout.close(2));
    assert_eq!(layout.active(), Some(0));
    assert_eq!(layout.count(), 2);
}

#[test]
fn closing_every_view_leaves_no_active_view() {
    let mut layout = layout_with(2);
    assert!(layout.close(0));
    assert!(layout.close(0));
    assert_eq!(layout.count(), 0);
    assert_eq!(layout.active(), None);
    assert!(layout.places().is_empty());
}

#[test]
fn closing_or_activating_a_missing_view_changes_nothing() {
    let mut layout = layout_with(2);
    assert!(!layout.close(2));
    assert!(!layout.activate(2));
    assert_eq!(layout.count(), 2);
    assert_eq!(layout.active(), Some(1));
}

#[test]
fn single_mode_gives_the_active_view_the_whole_area() {
    let mut layout = layout_with(3);
    assert!(layout.activate(1));
    layout.set_mode(LayoutMode::Single);
    let places = layout.places();
    assert_eq!(places.len(), 3);
    assert_eq!(places[0], None);
    assert_eq!(
        places[1],
        Some(Place {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0
        })
    );
    assert_eq!(places[2], None);
}

#[test]
fn toggling_the_mode_maximises_and_restores() {
    let mut layout = layout_with(2);
    assert_eq!(layout.toggle_mode(), LayoutMode::Single);
    assert_eq!(layout.mode(), LayoutMode::Single);
    assert_eq!(layout.toggle_mode(), LayoutMode::Tiled);
    assert_eq!(grid(&layout).len(), 2);
}

#[test]
fn closing_in_single_mode_moves_the_full_area_to_the_new_active_view() {
    let mut layout = layout_with(2);
    layout.set_mode(LayoutMode::Single);
    assert!(layout.close(1));
    assert_eq!(layout.mode(), LayoutMode::Single);
    assert_eq!(layout.active(), Some(0));
    assert!(layout.places()[0].is_some());
}
