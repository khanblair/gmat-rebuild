//! Paints an orbit scene plan with GPUI quads, paths and the body's disc image.

use std::sync::Arc;

use gpui_kit::{
    App, BorderStyle, Bounds, Corners, Font, Hsla, Pixels, Point, RenderImage, SharedString,
    TextAlign, TextRun, Window, point, px, quad, rgb, size, transparent_black,
};

use crate::orbit_scene::{ScenePlan, Trail};
use crate::plot_common::{MARKER_RADIUS, Pen, TRAIL_WIDTH, paint_marker, stroke};
use crate::style::{SeriesStyle, marker_path};

/// Size of an axis name, and its distance from the end of the axis, in pixels.
const AXIS_TEXT_SIZE: f32 = 12.0;
const AXIS_GAP: f32 = 4.0;
/// Stroke width of a grid line, in pixels.
const GRID_WIDTH: f32 = 1.0;
/// Concentric discs that make up the shading of the body.
const SHADE_BANDS: usize = 12;
/// Body colour at full light, as RGB.
const BODY_RGB: [f32; 3] = [154.0, 163.0, 174.0];
/// Direction the light comes from, in the screen plane: up and to the left.
const LIGHT: (f32, f32) = (-0.6, -0.8);
/// Width of the halo on each side of a trail or marker, in pixels, drawn when a texture is shown.
const HALO_WIDTH: f32 = 1.5;
/// Colour of the halo: the `space` token, the dark background of the 3D view in both themes.
/// It stays dark over bright textures, so the trails keep their contrast.
const HALO_RGB: u32 = 0x05070A;

/// What to paint: the scene plan, the body's disc image for the current camera (None for the
/// shaded fallback), and the grid colour.
pub struct PlanFrame<'a> {
    pub plan: &'a ScenePlan,
    pub disc: Option<&'a Arc<RenderImage>>,
    pub grid: Hsla,
}

/// Paints the whole frame into `bounds`. `style` gives each object its colour, dash and marker.
/// Trails use the dark-theme series colours, because the view's background is `space` in both themes.
pub fn paint_plan(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    frame: PlanFrame<'_>,
    style: impl Fn(usize) -> SeriesStyle,
) {
    let PlanFrame { plan, disc, grid } = frame;
    let origin = bounds.origin;
    paint_body(window, origin, plan.body, disc);
    for line in &plan.grid {
        let pen = Pen {
            width: GRID_WIDTH,
            dash: None,
        };
        stroke(window, origin, line, pen, grid);
    }
    for line in &plan.reference {
        let dash: Vec<Pixels> = line.kind.dash().iter().map(|&len| px(len)).collect();
        let pen = Pen {
            width: GRID_WIDTH,
            dash: (!dash.is_empty()).then_some(dash.as_slice()),
        };
        stroke(window, origin, &line.run, pen, grid);
    }
    let halo = disc.map(|_| Hsla::from(rgb(HALO_RGB)));
    for trail in &plan.trails {
        paint_trail(window, origin, trail, style(trail.object), halo);
    }
}

/// The axis names to write, where they go, and how they look.
pub struct AxisNames<'a> {
    pub names: &'a [(&'static str, (f32, f32))],
    pub font: &'a Font,
    pub color: Hsla,
}

/// Writes each axis name just past the end of its axis.
pub fn paint_axis_names(
    window: &mut Window,
    cx: &mut App,
    origin: Point<Pixels>,
    axes: AxisNames<'_>,
) {
    for &(name, (x, y)) in axes.names {
        let run = TextRun {
            len: name.len(),
            font: axes.font.clone(),
            color: axes.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(
            SharedString::from(name),
            px(AXIS_TEXT_SIZE),
            &[run],
            None,
        );
        let at = origin + point(px(x + AXIS_GAP), px(y - AXIS_TEXT_SIZE));
        // A name that cannot be painted leaves its axis without one, nothing else.
        line.paint(at, px(AXIS_TEXT_SIZE), TextAlign::Left, None, window, cx)
            .ok();
    }
}

/// Paints one object's trail runs and its marker. With a halo, each run and the marker
/// are outlined first, so they stay visible over a bright texture.
fn paint_trail(
    window: &mut Window,
    origin: Point<Pixels>,
    trail: &Trail,
    series: SeriesStyle,
    halo: Option<Hsla>,
) {
    let color = series.color(true);
    let dash = series.dash_pixels();
    for run in &trail.runs {
        if let Some(halo) = halo {
            let pen = Pen {
                width: TRAIL_WIDTH + 2.0 * HALO_WIDTH,
                dash: dash.as_deref(),
            };
            stroke(window, origin, run, pen, halo);
        }
        let pen = Pen {
            width: TRAIL_WIDTH,
            dash: dash.as_deref(),
        };
        stroke(window, origin, run, pen, color);
    }
    if let Some((x, y)) = trail.marker {
        let center = point(origin.x + px(x), origin.y + px(y));
        let halo_marker = halo.zip(marker_path(
            series.marker,
            center,
            MARKER_RADIUS + HALO_WIDTH,
        ));
        if let Some((halo, path)) = halo_marker {
            window.paint_path(path, halo);
        }
        paint_marker(window, series.marker, center, color);
    }
}

/// The body: its disc image when there is one, otherwise stacked discs, each smaller and
/// offset towards the light.
fn paint_body(
    window: &mut Window,
    origin: Point<Pixels>,
    (cx, cy, radius): (f32, f32, f32),
    disc: Option<&Arc<RenderImage>>,
) {
    if radius < 1.0 {
        return;
    }
    if let Some(disc) = disc {
        let bounds = Bounds {
            origin: point(origin.x + px(cx - radius), origin.y + px(cy - radius)),
            size: size(px(2.0 * radius), px(2.0 * radius)),
        };
        // The disc is transparent outside the body's circle, so it needs no clipping.
        window
            .paint_image(
                bounds,
                bounds,
                Corners::all(px(0.0)),
                Arc::clone(disc),
                0,
                false,
            )
            .ok();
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
