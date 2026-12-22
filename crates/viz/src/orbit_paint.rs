//! Paints an orbit scene plan with GPUI quads and paths: the shaded body, the
//! grid, and the trails with their dashes and markers.

use gpui_kit::{
    BorderStyle, Bounds, Hsla, Pixels, Point, Window, point, px, quad, rgb, size, transparent_black,
};

use crate::orbit_scene::ScenePlan;
use crate::plot_common::{Pen, TRAIL_WIDTH, paint_marker, stroke};
use crate::style::SeriesStyle;

/// Stroke width of a grid line, in pixels.
const GRID_WIDTH: f32 = 1.0;
/// Concentric discs that make up the shading of the body.
const SHADE_BANDS: usize = 12;
/// Body colour at full light, as RGB.
const BODY_RGB: [f32; 3] = [154.0, 163.0, 174.0];
/// Direction the light comes from, in the screen plane: up and to the left.
const LIGHT: (f32, f32) = (-0.6, -0.8);

/// Paints the whole plan into `bounds`. `style` gives each object its colour, dash and marker.
/// Trails use the dark-theme series colours, because the view's background is `space` in both themes.
pub fn paint_plan(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    plan: &ScenePlan,
    grid: Hsla,
    style: impl Fn(usize) -> SeriesStyle,
) {
    let origin = bounds.origin;
    paint_body(window, origin, plan.body);
    for line in &plan.grid {
        let pen = Pen {
            width: GRID_WIDTH,
            dash: None,
        };
        stroke(window, origin, line, pen, grid);
    }
    for trail in &plan.trails {
        let series = style(trail.object);
        let color = series.color(true);
        let dash = series.dash_pixels();
        for run in &trail.runs {
            let pen = Pen {
                width: TRAIL_WIDTH,
                dash: dash.as_deref(),
            };
            stroke(window, origin, run, pen, color);
        }
        if let Some((x, y)) = trail.marker {
            let center = point(origin.x + px(x), origin.y + px(y));
            paint_marker(window, series.marker, center, color);
        }
    }
}

/// A shaded disc: stacked discs, each smaller and offset towards the light.
fn paint_body(window: &mut Window, origin: Point<Pixels>, (cx, cy, radius): (f32, f32, f32)) {
    if radius < 1.0 {
        return;
    }
    for band in 0..SHADE_BANDS {
        let t = band as f32 / (SHADE_BANDS - 1) as f32;
        let shift = 0.5 * t * radius;
        let r = radius * (1.0 - 0.9 * t);
        let x = cx + LIGHT.0 * shift;
        let y = cy + LIGHT.1 * shift;
        let brightness = 0.3 + 0.7 * t;
        let [red, green, blue] = BODY_RGB.map(|c| (c * brightness) as u32);
        let hex = (red << 16) | (green << 8) | blue;
        window.paint_quad(quad(
            Bounds {
                origin: point(origin.x + px(x - r), origin.y + px(y - r)),
                size: size(px(2.0 * r), px(2.0 * r)),
            },
            px(r),
            rgb(hex),
            px(0.0),
            transparent_black(),
            BorderStyle::default(),
        ));
    }
}
