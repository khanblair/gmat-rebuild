//! Parts of the orbit view around the drawing: the reset button and the canvas that
//! holds the 3D scene. The top bar, mode buttons and legend are in `plot_common`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::{
    ClickEvent, Context, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, canvas, component::Theme, div,
    px, rgb,
};
use ui::tokens::{CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_3, TYPE_LABEL_SIZE};

use crate::{
    orbit_model::OrbitPlotModel,
    orbit_paint::{PlanFrame, paint_plan},
    orbit_scene,
    orbit_sphere::disc_side,
    orbit_view::OrbitPlotView,
    style::series,
};

/// Background of the 3D view. The `space` token is the same in both themes.
const SPACE: u32 = 0x05070A;

/// The reset button: fits the data again and sets the default angles.
pub fn reset_button(
    view: &OrbitPlotView,
    theme: &Theme,
    cx: &mut Context<OrbitPlotView>,
) -> impl IntoElement {
    div()
        .id("orbit-plot-reset")
        .track_focus(view.reset_focus())
        .tab_stop(true)
        .test_support()
        .aria_label("Reset view")
        .h(px(CONTROL_HEIGHT))
        .px(px(SPACE_3))
        .flex()
        .items_center()
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border)
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.foreground)
        .child("Reset view")
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.reset_view(cx);
        }))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                this.reset_view(cx);
            }
        }))
}

/// The 3D canvas. Mouse drags rotate, Shift-drag or right-drag pans, and the wheel zooms.
/// Keys: arrows turn, Shift with an arrow pans, + and - zoom, 0 resets.
pub fn orbit_canvas(
    view: &OrbitPlotView,
    model: Rc<RefCell<OrbitPlotModel>>,
    theme: &Theme,
    cx: &mut Context<OrbitPlotView>,
) -> impl IntoElement {
    let camera = view.camera();
    let body_radius = view.body_radius();
    let size_cell: Rc<Cell<(f32, f32)>> = view.view_size();
    let cursor = view.playback().cursor();
    let source = view.body_source();
    let disc_cache = Rc::clone(&view.texture.disc);
    let grid = theme.foreground;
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
        .flex_1()
        .min_w_0()
        .min_h_0()
        .bg(rgb(SPACE))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let width = f32::from(bounds.size.width);
                    let height = f32::from(bounds.size.height);
                    size_cell.set((width, height));
                    let plan = orbit_scene::plan_at(
                        &model.borrow(),
                        &camera,
                        (width, height),
                        body_radius,
                        cursor,
                    );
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
                },
            )
            .size_full(),
        )
}
