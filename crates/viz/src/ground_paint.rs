//! Paints a ground track plan with GPUI: the map image under the grid, the grid,
//! the trails with their dashes and markers, and the station rings.

use std::sync::Arc;

use gpui_kit::{Bounds, Corners, Hsla, PathBuilder, Pixels, Point, RenderImage, Window, point, px};

use crate::ground_scene::ScenePlan;
use crate::plot_common::{Pen, TRAIL_WIDTH, paint_marker, stroke};
use crate::style::series;

/// Stroke width of a grid line, in pixels.
const GRID_WIDTH: f32 = 1.0;
/// Radius of a station ring, in pixels.
const STATION_RADIUS: f32 = 5.0;
/// Segments in a station ring.
const RING_SEGMENTS: usize = 16;

/// Colours of the map's own parts: the grid and the station rings.
#[derive(Clone, Copy)]
pub struct MapColors {
    pub grid: Hsla,
    pub station: Hsla,
}

/// Paints the whole map into `bounds`. The image, if any, is drawn first, under the grid.
/// Each object takes its colour, dash and marker from the series styles. Trails use the
/// dark-theme series colours, because the map is drawn the same way in both themes.
pub fn paint_map(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    plan: &ScenePlan,
    image: Option<&Arc<RenderImage>>,
    colors: MapColors,
) {
    let origin = bounds.origin;
    if let Some(image) = image {
        window
            .paint_image(
                bounds,
                bounds,
                Corners::all(px(0.0)),
                Arc::clone(image),
                0,
                false,
            )
            .ok();
    }
    let grid_pen = Pen {
        width: GRID_WIDTH,
        dash: None,
    };
    for line in &plan.grid {
        stroke(window, origin, line, grid_pen, colors.grid);
    }
    for trail in &plan.trails {
        let style = series(trail.object);
        let color = style.color(true);
        let dash = style.dash_pixels();
        let pen = Pen {
            width: TRAIL_WIDTH,
            dash: dash.as_deref(),
        };
        for run in &trail.runs {
            stroke(window, origin, run, pen, color);
        }
        if let Some((x, y)) = trail.marker {
            let center = point(origin.x + px(x), origin.y + px(y));
            paint_marker(window, style.marker, center, color);
        }
    }
    for &(x, y) in &plan.stations {
        paint_ring(
            window,
            point(origin.x + px(x), origin.y + px(y)),
            colors.station,
        );
    }
}

/// A station: an open ring. Series markers are filled, so the ring stays distinct from them.
fn paint_ring(window: &mut Window, center: Point<Pixels>, color: Hsla) {
    let mut builder = PathBuilder::stroke(px(TRAIL_WIDTH));
    for i in 0..=RING_SEGMENTS {
        let angle = i as f32 * std::f32::consts::TAU / RING_SEGMENTS as f32;
        let at = point(
            center.x + px(STATION_RADIUS * angle.cos()),
            center.y + px(STATION_RADIUS * angle.sin()),
        );
        if i == 0 {
            builder.move_to(at);
        } else {
            builder.line_to(at);
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}
