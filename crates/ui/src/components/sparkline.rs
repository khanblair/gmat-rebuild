//! A small line of how far a solver's goals were from their targets, one point per iteration,
//! on a log scale so a miss of a thousand kilometres and of a metre both show.

use gpui_kit::{Hsla, IntoElement, PathBuilder, Styled, canvas, point, px};

/// The smallest and largest power of ten the line shows.
const LOW: f64 = -5.0;
const HIGH: f64 = 4.0;

/// Where each miss sits in a `width` by `height` box, with 1 px kept free at the edges.
fn points(misses: &[f64], width: f32, height: f32) -> Vec<(f32, f32)> {
    let step = if misses.len() > 1 {
        (width - 2.0) / (misses.len() - 1) as f32
    } else {
        0.0
    };
    misses
        .iter()
        .enumerate()
        .map(|(ix, miss)| {
            let x = if misses.len() > 1 {
                1.0 + step * ix as f32
            } else {
                width / 2.0
            };
            let level = miss.abs().max(1e-5).log10().clamp(LOW, HIGH);
            let share = ((level - LOW) / (HIGH - LOW)) as f32;
            (x, height - 1.0 - share * (height - 2.0))
        })
        .collect()
}

/// The line of `misses` in a box of this size. No misses draw nothing.
pub fn miss_sparkline(
    misses: Vec<f64>,
    width: f32,
    height: f32,
    stroke: f32,
    color: Hsla,
) -> impl IntoElement {
    let mut line = points(&misses, width, height);
    if let [(x, y)] = line[..] {
        line = vec![(x - 1.0, y), (x + 1.0, y)];
    }
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let mut path = PathBuilder::stroke(px(stroke));
            for (ix, (x, y)) in line.iter().enumerate() {
                let at = point(bounds.origin.x + px(*x), bounds.origin.y + px(*y));
                if ix == 0 {
                    path.move_to(at);
                } else {
                    path.line_to(at);
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .flex_none()
    .w(px(width))
    .h(px(height))
}

#[cfg(test)]
mod tests {
    use super::points;

    #[test]
    fn a_smaller_miss_sits_lower_and_the_ends_reach_the_edges() {
        let line = points(&[100.0, 0.001], 34.0, 12.0);
        assert_eq!(line.len(), 2);
        assert_eq!((line[0].0, line[1].0), (1.0, 33.0));
        assert!(line[0].1 < line[1].1, "the larger miss is higher up");
    }
}
