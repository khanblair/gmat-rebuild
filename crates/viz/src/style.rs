//! Series colors, dash patterns and marker shapes from `docs/ui-tokens.md`.
//!
//! Each curve gets a color, a dash pattern and a marker, so curves stay
//! apart when color is not seen. Curves past the fifth reuse the styles in turn.

use gpui_kit::{Hsla, Path, PathBuilder, Pixels, Point, px, rgb};

/// Marker shape at the end of a curve and in the legend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Marker {
    Circle,
    Square,
    Triangle,
    Diamond,
    Cross,
}

/// Style of one curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeriesStyle {
    /// Light-theme color, `0xRRGGBB`.
    pub light: u32,
    /// Dark-theme color, `0xRRGGBB`.
    pub dark: u32,
    pub marker: Marker,
    /// Dash lengths in pixels. Empty means a solid line.
    pub dash: &'static [f32],
}

/// The five series from `docs/ui-tokens.md`, in `chart.1` to `chart.5` order.
pub const SERIES: [SeriesStyle; 5] = [
    SeriesStyle {
        light: 0x00629B,
        dark: 0x56B4E9,
        marker: Marker::Circle,
        dash: &[],
    },
    SeriesStyle {
        light: 0xB34F00,
        dark: 0xE69F00,
        marker: Marker::Square,
        dash: &[8.0, 4.0],
    },
    SeriesStyle {
        light: 0x007A5A,
        dark: 0x2FBF95,
        marker: Marker::Triangle,
        dash: &[2.0, 3.0],
    },
    SeriesStyle {
        light: 0xA34E7C,
        dark: 0xE08BB8,
        marker: Marker::Diamond,
        dash: &[8.0, 3.0, 2.0, 3.0],
    },
    SeriesStyle {
        light: 0x806000,
        dark: 0xF0E442,
        marker: Marker::Cross,
        dash: &[14.0, 4.0],
    },
];

/// Style for curve `index`, cycling through [`SERIES`].
pub fn series(index: usize) -> SeriesStyle {
    SERIES[index % SERIES.len()]
}

impl SeriesStyle {
    /// The curve color for the active theme.
    pub fn color(&self, dark: bool) -> Hsla {
        let hex = if dark { self.dark } else { self.light };
        Hsla::from(rgb(hex))
    }

    /// The dash lengths as pixels, or `None` for a solid line.
    pub fn dash_pixels(&self) -> Option<Vec<Pixels>> {
        if self.dash.is_empty() {
            None
        } else {
            Some(self.dash.iter().map(|len| px(*len)).collect())
        }
    }
}

/// Outline of a marker centred on `center` with `radius` pixels from centre to edge.
pub fn marker_path(marker: Marker, center: Point<Pixels>, radius: f32) -> Option<Path> {
    let r = radius;
    let shape: Vec<(f32, f32)> = match marker {
        Marker::Square => vec![(-r, -r), (r, -r), (r, r), (-r, r)],
        Marker::Triangle => vec![(0.0, -r), (r, r), (-r, r)],
        Marker::Diamond => vec![(0.0, -r), (r, 0.0), (0.0, r), (-r, 0.0)],
        Marker::Cross => {
            let w = r * 0.3;
            vec![
                (-w, -r),
                (w, -r),
                (w, -w),
                (r, -w),
                (r, w),
                (w, w),
                (w, r),
                (-w, r),
                (-w, w),
                (-r, w),
                (-r, -w),
                (-w, -w),
            ]
        }
        Marker::Circle => (0..16)
            .map(|i| {
                let angle = i as f32 * std::f32::consts::TAU / 16.0;
                (r * angle.cos(), r * angle.sin())
            })
            .collect(),
    };
    let mut builder = PathBuilder::fill();
    for (ix, (dx, dy)) in shape.iter().enumerate() {
        let point = Point {
            x: center.x + px(*dx),
            y: center.y + px(*dy),
        };
        if ix == 0 {
            builder.move_to(point);
        } else {
            builder.line_to(point);
        }
    }
    builder.close();
    builder.build().ok()
}

#[cfg(test)]
#[path = "style_tests.rs"]
mod tests;
