//! The desktop app: startup and windows.

#![forbid(unsafe_code)]

mod actions;
mod agent_chat;
#[cfg(test)]
mod agent_chat_tests;
#[cfg(test)]
mod agent_controls_window_tests;
#[cfg(test)]
mod agent_fix_tests;
#[cfg(test)]
mod agent_guard_window_tests;
mod agent_jobs;
mod agent_mission;
#[cfg(test)]
mod agent_mode_window_tests;
#[cfg(test)]
mod agent_new_chat_window_tests;
#[cfg(test)]
mod agent_panel_conv_tests;
#[cfg(test)]
mod agent_panel_tests;
mod agent_permissions;
#[cfg(test)]
mod agent_plan_window_tests;
mod agent_relay;
#[cfg(test)]
mod agent_repair_window_tests;
mod agent_run_gate;
#[cfg(test)]
mod agent_run_window_tests;
mod agent_spawn;
#[cfg(test)]
mod agent_tests;
mod agent_undo;
#[cfg(test)]
mod agent_window_support;
#[cfg(test)]
mod agent_window_tests;
mod agent_wiring;
#[cfg(test)]
mod agent_wiring_tests;
mod app_menu;
#[cfg(test)]
mod app_menu_focus_tests;
#[cfg(test)]
mod app_menu_tests;
mod command_templates;
#[cfg(test)]
mod completion_live_tests;
mod confirm_dialog;
mod documents;
#[cfg(test)]
mod documents_window_tests;
#[cfg(all(feature = "driver", not(test)))]
mod driver_provider;
#[cfg(feature = "driver")]
mod driver_storage;
#[cfg(test)]
mod empty_state_tests;
mod field_units;
mod gmat_install;
mod gmat_window;
mod gmat_wiring;
#[cfg(test)]
mod gmat_wiring_tests;
mod goal_units;
mod header_miss;
#[cfg(test)]
mod help_window_tests;
mod help_wiring;
mod load_rows;
mod mcp_approval;
#[cfg(test)]
mod mcp_run_results_window_tests;
#[cfg(test)]
mod mcp_run_window_tests;
mod mcp_socket;
#[cfg(test)]
mod mcp_window_tests;
mod mcp_wiring;
#[cfg(test)]
mod mcp_wiring_hold_window_tests;
#[cfg(test)]
mod messages_tests;
mod mission_book;
mod mission_close;
mod mission_events;
#[cfg(test)]
mod mission_nested_tests;
mod mission_ops;
#[cfg(test)]
mod mission_ops_tests;
#[cfg(test)]
mod mission_template_live_tests;
#[cfg(test)]
mod mission_window_tests;
#[cfg(test)]
mod model_choice_tests;
mod new_mission;
#[cfg(test)]
mod new_mission_tests;
mod outline_lit;
#[cfg(test)]
mod outline_tests;
mod output_load;
#[cfg(test)]
mod output_tests;
mod output_wiring;
#[cfg(test)]
mod output_wiring_tests;
mod panels;
mod plots;
mod progress;
mod provider_settings_store;
#[cfg(test)]
mod provider_settings_store_more_tests;
#[cfg(test)]
mod provider_settings_store_tests;
#[cfg(test)]
mod provider_settings_tests;
mod provider_settings_wiring;
#[cfg(test)]
mod provider_settings_wiring_tests;
mod recent_missions;
#[cfg(test)]
mod recent_missions_tests;
mod record_sheet;
mod record_wiring;
mod report_writer;
mod resource_book;
mod resource_catalog;
#[cfg(test)]
mod resource_catalog_tests;
mod resource_events;
#[cfg(test)]
mod resource_forms_tests;
mod resource_line;
mod resource_ops;
mod resource_rules;
#[cfg(test)]
mod resource_tests;
mod run_config;
mod run_confirm;
mod run_controller;
mod run_controller_follow;
#[cfg(test)]
mod run_fix2_state_tests;
#[cfg(test)]
mod run_fix2_tests;
#[cfg(test)]
mod run_kill_live_tests;
#[cfg(test)]
mod run_live_tests;
mod run_log_store;
#[cfg(test)]
mod run_log_tests;
#[cfg(test)]
mod run_real_engine_tests;
mod run_setup;
#[cfg(test)]
mod run_test_summary;
#[cfg(test)]
mod run_test_support;
#[cfg(test)]
mod run_toolbar_tests;
#[cfg(test)]
mod run_wiring_tests;
mod script_completion;
mod script_diagnostics;
#[cfg(test)]
mod script_diagnostics_tests;
#[cfg(test)]
mod script_feed_window_tests;
mod script_gate;
#[cfg(test)]
mod script_gate_tests;
mod script_pane;
#[cfg(test)]
mod script_pane_tests;
#[cfg(test)]
mod script_safety_tests;
#[cfg(test)]
mod script_state_table_tests;
mod script_tabs;
#[cfg(test)]
mod script_tabs_tests;
mod script_wiring;
mod settings_apply;
#[cfg(test)]
mod settings_dialog_tests;
#[cfg(test)]
mod settings_holders_tests;
mod shell;
mod shell_actions;
mod shell_agent_panel;
mod shell_body;
mod shell_documents;
mod shell_editor_actions;
mod shell_panels;
mod shell_provider_settings;
#[cfg(test)]
mod shell_test_api;
#[cfg(test)]
mod shell_tests;
mod solver_limit;
mod solver_shown;
mod summary_book;
mod summary_ops;
#[cfg(test)]
mod summary_tests;
#[cfg(test)]
mod summary_window_tests;
mod summary_wiring;
mod ui_settings;
mod update_check;
mod view_actions;
mod view_arrange;
mod view_facts;
mod view_snapshot;
#[cfg(test)]
mod view_window_tests;
mod view_wiring;
mod workspace_actions;
mod workspace_files;
#[cfg(test)]
mod workspace_files_tests;

use gpui_kit::{
    AppContext as _, Bounds, TaskExt as _, WindowBounds, WindowOptions, component::TitleBar, px,
    size,
};
use ui::tokens::{
    WINDOW_DEFAULT_HEIGHT, WINDOW_DEFAULT_WIDTH, WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH,
};

use crate::{run_config::RunAppConfig, shell::MainWindow};

/// The saved provider settings. A `driver` build keeps keys in memory, never in the Keychain.
fn provider_storage(path: std::path::PathBuf) -> provider_settings_store::ProviderStorage {
    #[cfg(feature = "driver")]
    return driver_storage::storage(path);
    #[cfg(not(feature = "driver"))]
    provider_settings_store::ProviderStorage::keychain(path)
}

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
            cx.set_menus(app_menu::menus(&[]));
            match run_config::default_settings_path() {
                Ok(path) => cx.set_global(provider_storage(path)),
                Err(err) => eprintln!("{err}"),
            }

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
                cx.new(|cx| {
                    let mut main = MainWindow::new_with_config(run_config, window, cx);
                    main.check_updates_at_start(cx);
                    main
                })
            })
            .detach_and_log_err(cx);
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            cx.activate(true);
        });
}
