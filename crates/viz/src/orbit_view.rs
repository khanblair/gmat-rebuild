//! `OrbitPlotView`: a 3D orbit view around a central body, with a table view of
//! the same rows, a camera, and its states.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use engine_protocol::{PlotEndFrame, PlotOpenFrame, PlotPointsFrame};
use gpui_kit::{
    App, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render,
    ScrollEvent, ScrollStrategy, StatefulInteractiveElement as _, Styled, Task,
    TestSupportExt as _, UniformListScrollHandle, Window,
    assets::IconName as LucideIcon,
    component::{ActiveTheme as _, Icon, Sizable as _, Theme, h_flex, v_flex},
    div, px,
};
use ui::{
    components::panel_placeholder,
    tokens::{ICON_SMALL, SPACE_2, SPACE_3, SPACE_4, TYPE_DENSE_SIZE},
};

use crate::{
    orbit_camera::OrbitCamera,
    orbit_chrome::{orbit_canvas, reset_button},
    orbit_model::OrbitPlotModel,
    orbit_state::OrbitPlotState,
    orbit_table::render_orbit_table,
    orbit_texture::OrbitTextureState,
    playback::Playback,
    playback_chrome::PlaybackFocus,
    plot_common::{ModeButton, legend, meta_bar, mode_button},
    state::Status,
    view_table::row_after_key,
};

/// Radius of the default central body, Earth, in kilometres.
pub const EARTH_RADIUS_KM: f32 = 6378.137;
/// Radians of turn per arrow key.
const KEY_TURN: f32 = 0.05;
/// Share of the view side moved per shifted arrow key.
const KEY_PAN: f32 = 0.05;
/// Zoom step per + or - key.
const KEY_ZOOM: f32 = 1.1;
/// Radians of turn per pixel of drag.
const DRAG_TURN: f32 = 0.01;

/// Which view of the data is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrbitMode {
    Orbit,
    Table,
}

/// A mouse drag in progress: rotate, or pan when the right button or Shift is held.
#[derive(Debug, Clone, Copy)]
struct Drag {
    pan: bool,
    from: Point<Pixels>,
}

/// A 3D orbit view with a table view of the same rows.
pub struct OrbitPlotView {
    state: OrbitPlotState,
    mode: OrbitMode,
    selected_row: usize,
    camera: OrbitCamera,
    /// True until the user moves the camera. Until then each batch refits the data.
    auto_fit: bool,
    body_radius: f32,
    pub(crate) texture: OrbitTextureState,
    view_size: Rc<Cell<(f32, f32)>>,
    drag: Option<Drag>,
    orbit_focus: FocusHandle,
    orbit_mode_focus: FocusHandle,
    table_mode_focus: FocusHandle,
    reset_focus: FocusHandle,
    table_focus: FocusHandle,
    table_scroll: UniformListScrollHandle,
    pub(crate) playback: Playback,
    pub(crate) playback_focus: PlaybackFocus,
    /// The timer that ticks playback. Dropping it cancels the timer.
    pub(crate) play_task: Option<Task<()>>,
    /// True while a timer is running for playback, so only one runs at a time.
    pub(crate) ticking: bool,
}

impl OrbitPlotView {
    /// Creates a view in the empty state, showing the orbit around Earth.
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            state: OrbitPlotState::default(),
            mode: OrbitMode::Orbit,
            selected_row: 0,
            camera: OrbitCamera::default(),
            auto_fit: true,
            body_radius: EARTH_RADIUS_KM,
            texture: OrbitTextureState::default(),
            view_size: Rc::new(Cell::new((1.0, 1.0))),
            drag: None,
            // A handle passed to `track_focus` keeps its own tab-stop flag, so the
            // flag is set here; `tab_stop(true)` on the element alone does nothing.
            orbit_focus: cx.focus_handle().tab_stop(true),
            orbit_mode_focus: cx.focus_handle().tab_stop(true),
            table_mode_focus: cx.focus_handle().tab_stop(true),
            reset_focus: cx.focus_handle().tab_stop(true),
            table_focus: cx.focus_handle().tab_stop(true),
            table_scroll: UniformListScrollHandle::new(),
            playback: Playback::default(),
            playback_focus: PlaybackFocus::new(|| cx.focus_handle().tab_stop(true)),
            play_task: None,
            ticking: false,
        }
    }

    /// The plot's state and data.
    pub fn state(&self) -> &OrbitPlotState {
        &self.state
    }

    /// The playback position and speed.
    pub fn playback(&self) -> &Playback {
        &self.playback
    }

    /// The view being shown.
    pub fn mode(&self) -> OrbitMode {
        self.mode
    }

    /// The camera as the user left it.
    pub fn camera(&self) -> OrbitCamera {
        self.camera
    }

    /// The table row the keyboard cursor is on.
    pub fn selected_row(&self) -> usize {
        self.selected_row
    }

    /// Radius of the central body, in the data's units.
    pub fn body_radius(&self) -> f32 {
        self.body_radius
    }
    /// Sets the central body's radius, in the data's units, and refits the view.
    pub fn set_body_radius(&mut self, radius: f32, cx: &mut Context<Self>) {
        self.body_radius = radius;
        self.refit();
        cx.notify();
    }

    /// Opens a plot from the engine's plot-open frame.
    pub fn open(&mut self, frame: PlotOpenFrame, cx: &mut Context<Self>) {
        self.state.open(frame);
        self.selected_row = 0;
        self.auto_fit = true;
        self.playback.stop();
        self.sync_ticks(cx);
        self.refit();
        cx.notify();
    }

    /// Adds samples from the engine's plot-points frame.
    pub fn append(&mut self, frame: PlotPointsFrame, cx: &mut Context<Self>) {
        self.state.points(frame);
        self.refit();
        cx.notify();
    }

    /// Ends the plot from the engine's plot-end frame.
    pub fn end(&mut self, frame: PlotEndFrame, cx: &mut Context<Self>) {
        self.state.end(frame);
        cx.notify();
    }

    /// Shows an error in place of the view.
    pub fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.state.fail(message);
        cx.notify();
    }

    /// Switches between the orbit and the table.
    pub fn set_mode(&mut self, mode: OrbitMode, cx: &mut Context<Self>) {
        self.mode = mode;
        cx.notify();
    }

    /// Changes the camera. The user has taken over, so new batches no longer refit it.
    pub fn update_camera(&mut self, change: impl FnOnce(&mut OrbitCamera), cx: &mut Context<Self>) {
        self.auto_fit = false;
        change(&mut self.camera);
        self.camera.clamp();
        cx.notify();
    }

    /// Fits all the data again, and sets the default angles.
    pub fn reset_view(&mut self, cx: &mut Context<Self>) {
        self.camera.reset();
        self.auto_fit = true;
        self.refit();
        cx.notify();
    }

    /// Moves keyboard focus to one of the mode buttons.
    /// Enter or Space on a focused button switches to its view.
    pub fn focus_mode_button(&self, mode: OrbitMode, window: &mut Window, cx: &mut App) {
        match mode {
            OrbitMode::Orbit => self.orbit_mode_focus.focus(window, cx),
            OrbitMode::Table => self.table_mode_focus.focus(window, cx),
        }
    }

    /// Moves keyboard focus to the 3D view, so the camera keys reach it.
    pub fn focus_orbit(&self, window: &mut Window, cx: &mut App) {
        self.orbit_focus.focus(window, cx);
    }

    /// Moves keyboard focus to the table, so the arrow, Page, Home and End keys reach it.
    pub fn focus_table(&self, window: &mut Window, cx: &mut App) {
        self.table_focus.focus(window, cx);
    }

    pub(crate) fn table_scroll(&self) -> &UniformListScrollHandle {
        &self.table_scroll
    }

    pub(crate) fn table_focus(&self) -> &FocusHandle {
        &self.table_focus
    }

    pub(crate) fn orbit_focus(&self) -> &FocusHandle {
        &self.orbit_focus
    }

    pub(crate) fn orbit_mode_focus(&self) -> &FocusHandle {
        &self.orbit_mode_focus
    }

    pub(crate) fn table_mode_focus(&self) -> &FocusHandle {
        &self.table_mode_focus
    }

    pub(crate) fn reset_focus(&self) -> &FocusHandle {
        &self.reset_focus
    }

    /// Shared cell the 3D canvas writes its size into, read by the drag pan.
    pub(crate) fn view_size(&self) -> Rc<Cell<(f32, f32)>> {
        Rc::clone(&self.view_size)
    }

    /// Draws the streaming or filled plot: the top bar, the mode buttons, the body and the legend.
    fn render_data(
        &self,
        model: Rc<RefCell<OrbitPlotModel>>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let status = self.state.status_line();
        let name = model.borrow().name().to_owned();
        let body = match self.mode {
            OrbitMode::Orbit => orbit_canvas(self, Rc::clone(&model), theme, cx).into_any_element(),
            OrbitMode::Table => {
                render_orbit_table(self, Rc::clone(&model), theme, cx).into_any_element()
            }
        };
        let names = model.borrow().objects().to_vec();
        let legend_row = legend(names, theme);
        v_flex()
            .id("orbit-plot")
            .test_support()
            .aria_label(format!("{name} orbit view"))
            .size_full()
            .min_h_0()
            .min_w_0()
            .bg(theme.background)
            .on_key_down(cx.listener(OrbitPlotView::on_playback_key))
            .child(meta_bar(&name, status, theme))
            .child(
                h_flex()
                    .gap(px(SPACE_2))
                    .px(px(SPACE_3))
                    .pt(px(SPACE_2))
                    .flex_shrink_0()
                    .child(mode_button(
                        ModeButton {
                            id: "orbit-plot-mode-orbit",
                            label: "3D view",
                            focus: self.orbit_mode_focus(),
                            selected: self.mode == OrbitMode::Orbit,
                        },
                        theme,
                        cx,
                        |this: &mut OrbitPlotView, cx| this.set_mode(OrbitMode::Orbit, cx),
                    ))
                    .child(mode_button(
                        ModeButton {
                            id: "orbit-plot-mode-table",
                            label: "Table",
                            focus: self.table_mode_focus(),
                            selected: self.mode == OrbitMode::Table,
                        },
                        theme,
                        cx,
                        |this: &mut OrbitPlotView, cx| this.set_mode(OrbitMode::Table, cx),
                    ))
                    .child(reset_button(self, theme, cx)),
            )
            .child(self.playback_controls(theme, cx))
            .child(body)
            .child(
                div()
                    .px(px(SPACE_3))
                    .py(px(SPACE_2))
                    .flex_shrink_0()
                    .child(legend_row),
            )
    }

    /// Moves the table cursor for arrow, Page, Home and End keys.
    pub(crate) fn on_table_key(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.state.model().map_or(0, |model| model.borrow().len());
        if let Some(next) = row_after_key(event.keystroke.key.as_str(), self.selected_row, rows) {
            self.selected_row = next;
            self.table_scroll.scroll_to_item(next, ScrollStrategy::Top);
            cx.notify();
        }
    }

    /// Camera keys: arrows turn the view, Shift with an arrow pans it, + and - zoom, 0 resets.
    pub(crate) fn on_canvas_key(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let shift = event.keystroke.modifiers.shift;
        // Direction of the arrow keys, as (right, up).
        let (right, up) = match key {
            "left" => (-1.0, 0.0),
            "right" => (1.0, 0.0),
            "up" => (0.0, 1.0),
            "down" => (0.0, -1.0),
            "=" | "+" => {
                self.update_camera(|c| c.zoom_by(KEY_ZOOM), cx);
                return;
            }
            "-" => {
                self.update_camera(|c| c.zoom_by(1.0 / KEY_ZOOM), cx);
                return;
            }
            "0" => {
                self.reset_view(cx);
                return;
            }
            _ => return,
        };
        if shift {
            self.update_camera(|c| c.pan_by(right * KEY_PAN, up * KEY_PAN), cx);
        } else {
            self.update_camera(|c| c.rotate(right * KEY_TURN, up * KEY_TURN), cx);
        }
    }

    pub(crate) fn on_drag_start(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drag = Some(Drag {
            pan: event.button == MouseButton::Right || event.modifiers.shift,
            from: event.position,
        });
        self.orbit_focus.focus(window, cx);
    }

    pub(crate) fn on_drag_end(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.drag = None;
    }

    pub(crate) fn on_drag_move(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.pressed_button.is_none() {
            self.drag = None;
            return;
        }
        let Some(drag) = self.drag else {
            return;
        };
        let delta = event.position - drag.from;
        let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
        self.drag = Some(Drag {
            from: event.position,
            ..drag
        });
        if drag.pan {
            let (w, h) = self.view_size.get();
            let half = (w.min(h) * 0.5).max(1.0);
            self.update_camera(|c| c.pan_by(dx / half, dy / half), cx);
        } else {
            // Dragging right turns the front of the scene right, as the mouse moves.
            self.update_camera(|c| c.rotate(dx * DRAG_TURN, dy * DRAG_TURN), cx);
        }
    }

    pub(crate) fn on_scroll(
        &mut self,
        event: &ScrollEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dy = f32::from(event.delta.pixel_delta(px(16.0)).y);
        self.update_camera(|c| c.zoom_by((dy * 0.005).exp()), cx);
    }

    /// Recomputes the fit from the data and the body, while the user has not moved the camera.
    fn refit(&mut self) {
        if !self.auto_fit {
            return;
        }
        let extent = self
            .state
            .model()
            .map_or(0.0, |model| model.borrow().extent());
        self.camera.fit(extent.max(f64::from(self.body_radius)));
    }
}

impl Render for OrbitPlotView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        match self.state.status() {
            Status::Empty => v_flex()
                .id("orbit-plot-empty")
                .test_support()
                .aria_label("Run the mission to see this plot")
                .size_full()
                .bg(theme.background)
                .child(panel_placeholder(
                    LucideIcon::Activity,
                    "No plot yet",
                    "Run the mission to see this plot",
                    cx,
                ))
                .into_any_element(),
            Status::Error => {
                let message = self
                    .state
                    .error()
                    .unwrap_or("The plot could not be shown.")
                    .to_owned();
                v_flex()
                    .id("orbit-plot-error")
                    .test_support()
                    .aria_label(message.clone())
                    .size_full()
                    .p(px(SPACE_4))
                    .gap(px(SPACE_2))
                    .bg(theme.background)
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(SPACE_2))
                            .child(
                                Icon::new(LucideIcon::TriangleAlert)
                                    .with_size(px(ICON_SMALL))
                                    .text_color(theme.danger),
                            )
                            .child(
                                div()
                                    .text_size(px(TYPE_DENSE_SIZE))
                                    .text_color(theme.foreground)
                                    .child("Plot could not be shown"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(TYPE_DENSE_SIZE))
                            .text_color(theme.muted_foreground)
                            .child(message),
                    )
                    .into_any_element()
            }
            Status::Streaming | Status::Filled => match self.state.model().cloned() {
                Some(model) => self.render_data(model, &theme, cx).into_any_element(),
                None => div().into_any_element(),
            },
        }
    }
}
