//! The ground track's layout: its bar, the playback row, and the map or the table.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{
    AnyElement, Context, Div, Hsla, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, canvas, component::Theme,
    component::v_flex, div, px, relative, rgb,
};
use ui::tokens::{SPACE_2, SPACE_3, TYPE_DENSE_SIZE};

use crate::{
    ground_model::{GroundStation, GroundTrackModel},
    ground_paint::{MapColors, paint_map},
    ground_scene,
    ground_table::render_ground_table,
    ground_view::{GroundMode, GroundTrackView},
    plot_bar::{BarButton, bar_button, plot_bar},
    plot_common::legend,
};

/// Grid, labels and stations over the map image, in both themes. The image is dark in both.
const MAP_INK: u32 = 0xE8EDF2;

impl GroundTrackView {
    /// Replay, and the button that switches between the map and the table.
    fn bar_buttons(&self, theme: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (id, label, next) = match self.mode() {
            GroundMode::Map => ("ground-track-mode-table", "Data table", GroundMode::Table),
            GroundMode::Table => ("ground-track-mode-map", "Show plot", GroundMode::Map),
        };
        let replay = BarButton {
            id: "ground-track-replay",
            label: "Replay",
            focus: self.replay_focus(),
        };
        let mode = BarButton {
            id,
            label,
            focus: self.mode_focus(),
        };
        vec![
            bar_button(replay, theme, cx, Self::replay),
            bar_button(mode, theme, cx, move |this: &mut Self, cx| {
                this.set_mode(next, cx);
            }),
        ]
    }

    /// The map in its card: the image, the grid, the trails and the stations, labels on top.
    fn render_map(&self, model: Rc<RefCell<GroundTrackModel>>, theme: &Theme) -> Div {
        let stations = self.stations().to_vec();
        let image = self.map_image();
        // With no image the map is the theme background, so the ink follows the theme.
        let (ink, label_ink) = match image {
            Some(_) => (Hsla::from(rgb(MAP_INK)), Hsla::from(rgb(MAP_INK))),
            None => (theme.foreground, theme.muted_foreground),
        };
        let labels = map_labels(&stations, label_ink);
        let cursor = self.playback().cursor();
        let map = div()
            .id("ground-track-map")
            .test_support()
            .aria_label("Ground track map")
            .track_focus(self.map_focus())
            .tab_stop(true)
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(theme.background)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let width = f32::from(bounds.size.width);
                        let height = f32::from(bounds.size.height);
                        let plan = ground_scene::build_plan_at(
                            &model.borrow(),
                            &stations,
                            width,
                            height,
                            cursor,
                        );
                        let colors = MapColors {
                            grid: ink,
                            station: ink,
                        };
                        paint_map(window, bounds, &plan, image.as_ref(), colors);
                    },
                )
                .size_full(),
            )
            .children(labels);
        v_flex().flex_1().min_h_0().min_w_0().p(px(SPACE_3)).child(
            v_flex()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .border_1()
                .border_color(theme.border)
                .child(map),
        )
    }

    /// Draws the streaming or filled track.
    pub(crate) fn render_data(
        &self,
        model: Rc<RefCell<GroundTrackModel>>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let name = model.borrow().name().to_owned();
        let names = model.borrow().objects().to_vec();
        let details = vec![
            self.run_label().unwrap_or_default().to_owned(),
            self.state().status_line(),
        ];
        let row = self.replaying().then(|| {
            let epoch = self.epoch_text(&model.borrow());
            self.playback_controls(epoch, theme, cx)
        });
        let body = match self.mode() {
            GroundMode::Map => self.render_map(Rc::clone(&model), theme).into_any_element(),
            GroundMode::Table => {
                render_ground_table(self, Rc::clone(&model), theme, cx).into_any_element()
            }
        };
        v_flex()
            .id("ground-track")
            .test_support()
            .aria_label(format!("{name} ground track"))
            .size_full()
            .min_h_0()
            .min_w_0()
            .bg(theme.background)
            .on_key_down(cx.listener(Self::on_playback_key))
            .child(plot_bar(&name, details, self.bar_buttons(theme, cx), theme))
            .children(row)
            .child(body)
            .child(
                div()
                    .px(px(SPACE_3))
                    .pb(px(SPACE_2))
                    .flex_shrink_0()
                    .child(legend(names, theme.foreground)),
            )
    }
}

/// Labels for the grid and the stations, placed as fractions of the map so they follow its size.
fn map_labels(stations: &[GroundStation], ink: Hsla) -> Vec<Div> {
    let mut labels = Vec::new();
    for lat in [-60.0_f64, -30.0, 0.0, 30.0, 60.0] {
        let top = ((90.0 - lat) / 180.0) as f32;
        labels.push(map_label(format!("{lat:.0}°"), 0.0, top, ink));
    }
    for lon in (-180..=150).step_by(30) {
        let left = ((f64::from(lon) + 180.0) / 360.0) as f32;
        labels.push(map_label(format!("{lon}°"), left, 0.0, ink));
    }
    for station in stations {
        let left = ((station.longitude_deg + 180.0) / 360.0) as f32;
        let top = ((90.0 - station.latitude_deg) / 180.0) as f32;
        labels.push(map_label(station.name.clone(), left, top, ink).ml(px(SPACE_2)));
    }
    labels
}

fn map_label(text: String, left: f32, top: f32, ink: Hsla) -> Div {
    div()
        .absolute()
        .left(relative(left))
        .top(relative(top))
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(ink)
        .child(text)
}
