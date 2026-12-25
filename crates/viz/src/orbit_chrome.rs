//! Parts of the orbit view around the drawing: the reset button and the canvas that
//! holds the 3D scene. The top bar, mode buttons and legend are in `plot_common`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::{
    Context, Div, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, canvas, component::Theme, div,
    font, px, rgb,
};
use ui::tokens::{SPACE_3, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE};

use crate::{
    orbit_model::OrbitPlotModel,
    orbit_paint::{AxisNames, PlanFrame, paint_axis_names, paint_plan},
    orbit_scene,
    orbit_sphere::disc_side,
    orbit_view::OrbitPlotView,
    plot_common::legend,
    style::series,
};

/// Background of the 3D view. The `space` token is the same in both themes.
const SPACE: u32 = 0x05070A;
/// Text of the legend over the 3D view, in both themes.
const SPACE_TEXT: u32 = 0xA0AAB5;
/// Text of the camera hint over the 3D view, in both themes.
const SPACE_HINT: u32 = 0x7D8792;

/// The legend at the lower left and the camera hint at the lower right.
fn overlay(names: Vec<String>, theme: &Theme) -> Div {
    div()
        .absolute()
        .left(px(SPACE_3))
        .right(px(SPACE_3))
        .bottom(px(10.0))
        .flex()
        .flex_wrap()
        .items_end()
        .justify_between()
        .gap(px(SPACE_3))
        .child(legend(names, rgb(SPACE_TEXT).into()).text_size(px(TYPE_DENSE_SIZE)))
        .child(
            div()
                .min_w_0()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(rgb(SPACE_HINT))
                .child("Drag or use arrow keys to turn. Scroll or + and - to zoom."),
        )
}

/// The painted scene: the body, the grid, the trails and the axis names.
fn scene_canvas(
    view: &OrbitPlotView,
    model: Rc<RefCell<OrbitPlotModel>>,
    theme: &Theme,
) -> impl IntoElement {
    let camera = view.camera();
    let body_radius = view.body_radius();
    let size_cell: Rc<Cell<(f32, f32)>> = view.view_size();
    let cursor = view.playback().cursor();
    let source = view.body_source();
    let disc_cache = Rc::clone(&view.texture.disc);
    // The view is dark in both themes, so the grid is too light to follow the theme.
    let grid = rgb(SPACE_TEXT).into();
    let axis_font = font(theme.mono_font_family.clone());
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let width = f32::from(bounds.size.width);
            let height = f32::from(bounds.size.height);
            size_cell.set((width, height));
            let model = model.borrow();
            let plan = orbit_scene::plan_at(&model, &camera, (width, height), body_radius, cursor);
            let side = disc_side(2.0 * plan.body.2);
            // The body texture is laid out for the turntable: a framed camera gets a plain disc.
            let request = source
                .as_ref()
                .filter(|_| camera.frame.is_none())
                .map(|source| source.request(camera.yaw, camera.pitch, side));
            let disc = disc_cache.borrow_mut().disc(window, request);
            let frame = PlanFrame {
                plan: &plan,
                disc: disc.as_ref(),
                grid,
            };
            paint_plan(window, bounds, frame, series);
            let names = orbit_scene::axis_names(&model, &camera, (width, height), body_radius);
            let axes = AxisNames {
                names: &names,
                font: &axis_font,
                color: grid,
            };
            paint_axis_names(window, cx, bounds.origin, axes);
        },
    )
    .size_full()
}

/// The 3D canvas. Mouse drags rotate, Shift-drag or right-drag pans, and the wheel zooms.
/// Keys: arrows turn, Shift with an arrow pans, + and - zoom, 0 resets.
pub fn orbit_canvas(
    view: &OrbitPlotView,
    model: Rc<RefCell<OrbitPlotModel>>,
    theme: &Theme,
    cx: &mut Context<OrbitPlotView>,
) -> impl IntoElement {
    let names = model.borrow().objects().to_vec();
    div()
        .id("orbit-plot-canvas")
        .test_support()
        .aria_label("3D orbit view")
        .track_focus(view.orbit_focus())
        .tab_stop(true)
        .on_key_down(cx.listener(OrbitPlotView::on_canvas_key))
        .on_mouse_down(MouseButton::Left, cx.listener(OrbitPlotView::on_drag_start))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(OrbitPlotView::on_drag_start),
        )
        .on_mouse_up(MouseButton::Left, cx.listener(OrbitPlotView::on_drag_end))
        .on_mouse_up(MouseButton::Right, cx.listener(OrbitPlotView::on_drag_end))
        .on_mouse_move(cx.listener(OrbitPlotView::on_drag_move))
        .on_scroll(cx.listener(OrbitPlotView::on_scroll))
        .relative()
        .flex_1()
        .min_w_0()
        .min_h_0()
        // A zoomed body is larger than the view and would paint over what is around it.
        .overflow_hidden()
        .bg(rgb(SPACE))
        .child(scene_canvas(view, model, theme))
        .child(overlay(names, theme))
}
