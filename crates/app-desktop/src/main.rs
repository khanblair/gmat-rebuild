//! The desktop app: startup and windows.

#![forbid(unsafe_code)]

mod actions;
#[cfg(test)]
mod agent_fix_tests;
#[cfg(test)]
mod agent_panel_conv_tests;
#[cfg(test)]
mod agent_panel_tests;
#[cfg(test)]
mod agent_tests;
#[cfg(test)]
mod messages_tests;
#[cfg(test)]
mod output_tests;
mod panels;
#[cfg(test)]
mod provider_settings_tests;
mod run_config;
mod run_controller;
#[cfg(test)]
mod run_fix2_state_tests;
#[cfg(test)]
mod run_fix2_tests;
#[cfg(test)]
mod run_live_tests;
#[cfg(test)]
mod run_real_engine_tests;
#[cfg(test)]
mod run_test_support;
#[cfg(test)]
mod run_toolbar_tests;
#[cfg(test)]
mod run_wiring_tests;
mod shell;
#[cfg(test)]
mod shell_test_api;
#[cfg(test)]
mod shell_tests;

use gpui_kit::{
    AppContext as _, Bounds, TaskExt as _, WindowBounds, WindowOptions, component::TitleBar, px,
    size,
};
use ui::tokens::{
    WINDOW_DEFAULT_HEIGHT, WINDOW_DEFAULT_WIDTH, WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH,
};

use crate::{run_config::RunAppConfig, shell::MainWindow};

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            if let Err(err) = ui::init_theme(cx) {
                eprintln!("failed to load theme: {err}");
                std::process::exit(1);
            }
            actions::bind_keys(cx);

            let bounds = Bounds::centered(
                None,
                size(px(WINDOW_DEFAULT_WIDTH), px(WINDOW_DEFAULT_HEIGHT)),
                cx,
            );
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(WINDOW_MIN_WIDTH), px(WINDOW_MIN_HEIGHT))),
                ..TitleBar::window_options()
            };

            let run_config = RunAppConfig::from_env();
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| MainWindow::new_with_config(run_config, window, cx))
            })
            .detach_and_log_err(cx);
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            cx.activate(true);
        });
}
