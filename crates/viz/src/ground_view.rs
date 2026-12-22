//! `GroundTrackView`: an equirectangular map of ground tracks, with ground stations,
//! an optional map image, a table view of the same rows, and its states.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{
    App, AsyncApp, Context, Div, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, RenderImage, ScrollStrategy, StatefulInteractiveElement as _, Styled,
    Task, TestSupportExt as _, UniformListScrollHandle, WeakEntity, Window,
    assets::IconName as LucideIcon,
    canvas,
    component::{ActiveTheme as _, Icon, Sizable as _, Theme, h_flex, v_flex},
    div, px, relative,
};
use ui::{
    components::panel_placeholder,
    tokens::{ICON_SMALL, SPACE_2, SPACE_3, SPACE_4, TYPE_DENSE_SIZE},
};

use crate::{
    ground_model::{GroundPoint, GroundStation, GroundTrackModel, clamp_latitude, wrap_longitude},
    ground_paint::{MapColors, paint_map},
    ground_scene,
    ground_state::GroundTrackState,
    ground_table::render_ground_table,
    playback::Playback,
    playback_chrome::PlaybackFocus,
    plot_common::{ModeButton, legend, meta_bar, mode_button},
    state::Status,
    texture::{load_render_image, world_map_path},
    view_table::row_after_key,
};

/// Which view of the data is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroundMode {
    Map,
    Table,
}

/// An equirectangular map of ground tracks, with a table view of the same rows.
pub struct GroundTrackView {
    state: GroundTrackState,
    mode: GroundMode,
    selected_row: usize,
    stations: Vec<GroundStation>,
    map_image: Option<Arc<RenderImage>>,
    map_request: u64,
    /// The load in progress. Replacing or dropping it cancels the load.
    map_load: Option<Task<()>>,
    map_mode_focus: FocusHandle,
    table_mode_focus: FocusHandle,
    /// The map as a tab stop. Playback keys reach the view while the map has focus.
    map_focus: FocusHandle,
    table_focus: FocusHandle,
    table_scroll: UniformListScrollHandle,
    pub(crate) playback: Playback,
    pub(crate) playback_focus: PlaybackFocus,
    /// The timer that ticks playback. Dropping it cancels the timer.
    pub(crate) play_task: Option<Task<()>>,
    /// True while a timer is running for playback, so only one runs at a time.
    pub(crate) ticking: bool,
}

impl GroundTrackView {
    /// Creates a view in the empty state, with the map and no image.
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            state: GroundTrackState::default(),
            mode: GroundMode::Map,
            selected_row: 0,
            stations: Vec::new(),
            map_image: None,
            map_request: 0,
            map_load: None,
            // A handle passed to `track_focus` keeps its own tab-stop flag, so the
            // flag is set here; `tab_stop(true)` on the element alone does nothing.
            map_mode_focus: cx.focus_handle().tab_stop(true),
            table_mode_focus: cx.focus_handle().tab_stop(true),
            map_focus: cx.focus_handle().tab_stop(true),
            table_focus: cx.focus_handle().tab_stop(true),
            table_scroll: UniformListScrollHandle::new(),
            playback: Playback::default(),
            playback_focus: PlaybackFocus::new(|| cx.focus_handle().tab_stop(true)),
            play_task: None,
            ticking: false,
        }
    }

    /// The track's state and data.
    pub fn state(&self) -> &GroundTrackState {
        &self.state
    }

    /// The playback position and speed.
    pub fn playback(&self) -> &Playback {
        &self.playback
    }

    /// The view being shown.
    pub fn mode(&self) -> GroundMode {
        self.mode
    }

    /// The table row the keyboard cursor is on.
    pub fn selected_row(&self) -> usize {
        self.selected_row
    }

    /// The ground stations on the map.
    pub fn stations(&self) -> &[GroundStation] {
        &self.stations
    }

    /// True when a map image is loaded and drawn under the grid.
    pub fn map_image_loaded(&self) -> bool {
        self.map_image.is_some()
    }

    /// Opens a track with its object names. A new track replaces the old one.
    pub fn open(&mut self, name: &str, objects: &[String], cx: &mut Context<Self>) {
        self.state.open(name, objects);
        self.selected_row = 0;
        self.playback.stop();
        self.sync_ticks(cx);
        cx.notify();
    }

    /// Adds samples to the open track.
    pub fn append(&mut self, points: Vec<GroundPoint>, cx: &mut Context<Self>) {
        self.state.append(points);
        cx.notify();
    }

    /// Ends the track and records how many points were dropped.
    pub fn end(&mut self, name: &str, dropped_points: u64, cx: &mut Context<Self>) {
        self.state.end(name, dropped_points);
        cx.notify();
    }

    /// Shows an error in place of the view.
    pub fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.state.fail(message);
        cx.notify();
    }

    /// Sets the ground stations. Longitude is wrapped into -180 to 180 and latitude clamped to -90 to 90.
    pub fn set_stations(&mut self, stations: Vec<GroundStation>, cx: &mut Context<Self>) {
        self.stations = stations
            .into_iter()
            .map(|station| GroundStation {
                latitude_deg: clamp_latitude(station.latitude_deg),
                longitude_deg: wrap_longitude(station.longitude_deg),
                ..station
            })
            .collect();
        cx.notify();
    }

    /// Switches between the map and the table.
    pub fn set_mode(&mut self, mode: GroundMode, cx: &mut Context<Self>) {
        self.mode = mode;
        cx.notify();
    }

    /// Sets the map image from a file path, or clears it with `None`. The file is read and
    /// decoded in the background. A file that is missing or cannot be decoded leaves the grid alone.
    pub fn set_map_image(&mut self, path: Option<PathBuf>, cx: &mut Context<Self>) {
        self.map_request = self.map_request.wrapping_add(1);
        let request = self.map_request;
        self.map_image = None;
        self.map_load = path.map(|path| {
            cx.spawn(async move |this, cx| store_loaded_image(this, cx, path, request).await)
        });
        cx.notify();
    }

    /// Sets the caller-provided GMAT texture folder and loads its fixed Earth map.
    pub fn set_texture_folder(&mut self, folder: Option<PathBuf>, cx: &mut Context<Self>) {
        self.set_map_image(folder.as_deref().map(world_map_path), cx);
    }

    /// Moves keyboard focus to one of the mode buttons.
    /// Enter or Space on a focused button switches to its view.
    pub fn focus_mode_button(&self, mode: GroundMode, window: &mut Window, cx: &mut App) {
        match mode {
            GroundMode::Map => self.map_mode_focus.focus(window, cx),
            GroundMode::Table => self.table_mode_focus.focus(window, cx),
        }
    }

    /// Moves keyboard focus to the map, so the playback shortcut keys reach the view.
    pub fn focus_map(&self, window: &mut Window, cx: &mut App) {
        self.map_focus.focus(window, cx);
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

    pub(crate) fn map_mode_focus(&self) -> &FocusHandle {
        &self.map_mode_focus
    }

    pub(crate) fn table_mode_focus(&self) -> &FocusHandle {
        &self.table_mode_focus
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

    /// The map: the image, the grid, the trails and the stations, with the labels on top.
    fn render_map(&self, model: Rc<RefCell<GroundTrackModel>>, theme: &Theme) -> impl IntoElement {
        let stations = self.stations.clone();
        let labels = map_labels(&stations, theme);
        let image = self.map_image.clone();
        let cursor = self.playback.cursor();
        let grid = theme.foreground;
        let station_color = theme.foreground;
        div()
            .id("ground-track-map")
            .test_support()
            .aria_label("Ground track map")
            .track_focus(&self.map_focus)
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
                        paint_map(
                            window,
                            bounds,
                            &plan,
                            image.as_ref(),
                            MapColors {
                                grid,
                                station: station_color,
                            },
                        );
                    },
                )
                .size_full(),
            )
            .children(labels)
    }

    /// Draws the streaming or filled track: the top bar, the mode buttons, the body and the legend.
    fn render_data(
        &self,
        model: Rc<RefCell<GroundTrackModel>>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let status = self.state.status_line();
        let name = model.borrow().name().to_owned();
        let body = match self.mode {
            GroundMode::Map => self.render_map(Rc::clone(&model), theme).into_any_element(),
            GroundMode::Table => {
                render_ground_table(self, Rc::clone(&model), theme, cx).into_any_element()
            }
        };
        let names = model.borrow().objects().to_vec();
        let epoch = self.epoch_text(&model.borrow());
        v_flex()
            .id("ground-track")
            .test_support()
            .aria_label(format!("{name} ground track"))
            .size_full()
            .min_h_0()
            .min_w_0()
            .bg(theme.background)
            .on_key_down(cx.listener(GroundTrackView::on_playback_key))
            .child(meta_bar(&name, status, theme))
            .child(
                h_flex()
                    .gap(px(SPACE_2))
                    .px(px(SPACE_3))
                    .pt(px(SPACE_2))
                    .flex_shrink_0()
                    .child(mode_button(
                        ModeButton {
                            id: "ground-track-mode-map",
                            label: "Map",
                            focus: self.map_mode_focus(),
                            selected: self.mode == GroundMode::Map,
                        },
                        theme,
                        cx,
                        |this: &mut GroundTrackView, cx| this.set_mode(GroundMode::Map, cx),
                    ))
                    .child(mode_button(
                        ModeButton {
                            id: "ground-track-mode-table",
                            label: "Table",
                            focus: self.table_mode_focus(),
                            selected: self.mode == GroundMode::Table,
                        },
                        theme,
                        cx,
                        |this: &mut GroundTrackView, cx| this.set_mode(GroundMode::Table, cx),
                    )),
            )
            .child(self.playback_controls(epoch, theme, cx))
            .child(body)
            .child(
                div()
                    .px(px(SPACE_3))
                    .py(px(SPACE_2))
                    .flex_shrink_0()
                    .child(legend(names, theme)),
            )
    }
}

/// Labels for the grid and the stations, placed as fractions of the map so they follow its size.
fn map_labels(stations: &[GroundStation], theme: &Theme) -> Vec<Div> {
    let mut labels = Vec::new();
    for lat in [-60.0_f64, -30.0, 0.0, 30.0, 60.0] {
        let top = ((90.0 - lat) / 180.0) as f32;
        labels.push(map_label(format!("{lat:.0}°"), 0.0, top, theme));
    }
    for lon in (-180..=150).step_by(30) {
        let left = ((f64::from(lon) + 180.0) / 360.0) as f32;
        labels.push(map_label(format!("{lon}°"), left, 0.0, theme));
    }
    for station in stations {
        let left = ((station.longitude_deg + 180.0) / 360.0) as f32;
        let top = ((90.0 - station.latitude_deg) / 180.0) as f32;
        labels.push(map_label(station.name.clone(), left, top, theme).ml(px(SPACE_2)));
    }
    labels
}

fn map_label(text: String, left: f32, top: f32, theme: &Theme) -> Div {
    div()
        .absolute()
        .left(relative(left))
        .top(relative(top))
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.muted_foreground)
        .child(text)
}

/// Loads the map image in the background, then stores it in the view if the view still exists.
async fn store_loaded_image(
    this: WeakEntity<GroundTrackView>,
    cx: &mut AsyncApp,
    path: PathBuf,
    request: u64,
) {
    let image = cx
        .background_executor()
        .spawn(async move { load_map_image(&path) })
        .await;
    this.update(cx, |view, cx| {
        if view.map_request == request {
            view.map_image = image;
            cx.notify();
        }
    })
    .ok();
}

/// Reads and decodes a JPEG or PNG map image. Returns `None` for any other file, or when it
/// cannot be read or decoded.
fn load_map_image(path: &Path) -> Option<Arc<RenderImage>> {
    load_render_image(path)
}

impl Render for GroundTrackView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        match self.state.status() {
            Status::Empty => v_flex()
                .id("ground-track-empty")
                .test_support()
                .aria_label("Run the mission to see this track")
                .size_full()
                .bg(theme.background)
                .child(panel_placeholder(
                    LucideIcon::Activity,
                    "No ground track yet",
                    "Run the mission to see this track",
                    cx,
                ))
                .into_any_element(),
            Status::Error => {
                let message = self
                    .state
                    .error()
                    .unwrap_or("The ground track could not be shown.")
                    .to_owned();
                v_flex()
                    .id("ground-track-error")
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
                                    .child("Ground track could not be shown"),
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
