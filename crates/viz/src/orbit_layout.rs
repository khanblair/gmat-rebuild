//! The orbit view's layout: its bar, the playback row, and the 3D view or the table.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, component::Theme,
    component::v_flex,
};

use crate::{
    orbit_chrome::orbit_canvas,
    orbit_model::OrbitPlotModel,
    orbit_table::render_orbit_table,
    orbit_view::{OrbitMode, OrbitPlotView},
    plot_bar::{BarButton, bar_button, plot_bar},
};

impl OrbitPlotView {
    /// Replay, Reset view, and the button that switches between the 3D view and the table.
    fn bar_buttons(&self, theme: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (id, label, next) = match self.mode() {
            OrbitMode::Orbit => ("orbit-plot-mode-table", "Data table", OrbitMode::Table),
            OrbitMode::Table => ("orbit-plot-mode-orbit", "Show plot", OrbitMode::Orbit),
        };
        let replay = BarButton {
            id: "orbit-plot-replay",
            label: "Replay",
            focus: self.replay_focus(),
        };
        let reset = BarButton {
            id: "orbit-plot-reset",
            label: "Reset view",
            focus: self.reset_focus(),
        };
        let mode = BarButton {
            id,
            label,
            focus: self.mode_focus(),
        };
        vec![
            bar_button(replay, theme, cx, Self::replay),
            bar_button(reset, theme, cx, Self::reset_view),
            bar_button(mode, theme, cx, move |this: &mut Self, cx| {
                this.set_mode(next, cx);
            }),
        ]
    }

    /// Draws the streaming or filled plot.
    pub(crate) fn render_data(
        &self,
        model: Rc<RefCell<OrbitPlotModel>>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let name = model.borrow().name().to_owned();
        let details = vec![
            self.run_label().unwrap_or_default().to_owned(),
            self.state().status_line(),
        ];
        let row = self.replaying().then(|| self.playback_controls(theme, cx));
        let body = match self.mode() {
            OrbitMode::Orbit => orbit_canvas(self, Rc::clone(&model), theme, cx).into_any_element(),
            OrbitMode::Table => {
                render_orbit_table(self, Rc::clone(&model), theme, cx).into_any_element()
            }
        };
        v_flex()
            .id("orbit-plot")
            .test_support()
            .aria_label(format!("{name} orbit view"))
            .size_full()
            .min_h_0()
            .min_w_0()
            .bg(theme.background)
            .on_key_down(cx.listener(Self::on_playback_key))
            .child(plot_bar(&name, details, self.bar_buttons(theme, cx), theme))
            .children(row)
            .child(body)
    }
}
