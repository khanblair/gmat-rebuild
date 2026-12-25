//! Opening and closing the Settings screen on the main window.
//!
//! Kept apart from `shell.rs`, which is at the file limit.

use std::path::Path;

use gpui_kit::{Context, Entity, Subscription, Window};
use ui::components::{AgentPanel, ProviderSettings, ProviderSettingsEvent};

use crate::gmat_install::GmatInstall;
use crate::gmat_wiring::install_row_text;
use crate::panels::settings_engine::startup_plugins;
use crate::panels::settings_overlay::{EngineView, SettingsSection};
use crate::run_config::{RunAppConfig, validate_engine_config};
use crate::shell::MainWindow;

impl MainWindow {
    /// Routes the overlay's close event to `close_provider_settings`.
    pub(crate) fn subscribe_provider_close(
        provider_settings: &Entity<ProviderSettings>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(provider_settings, window, |this, _, event, window, cx| {
            if matches!(event, ProviderSettingsEvent::Close) {
                this.close_provider_settings(window, cx);
            }
        })
    }

    /// Redraws the shell when the agent panel changes while the Permissions page is shown, so
    /// the rules on screen stay current.
    pub(crate) fn watch_shown_rules(
        panel: &Entity<AgentPanel>,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.observe(panel, |this: &mut Self, _, cx| {
            let shows_rules = this.settings.shown() == SettingsSection::Permissions;
            if this.provider_settings_open && shows_rules {
                cx.notify();
            }
        })
    }

    /// Opens the Settings screen on the Providers page, as the agent panel's provider button does.
    pub fn open_provider_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings_dialog(SettingsSection::Providers, window, cx);
    }

    /// Opens the Settings screen on `section`, and checks the GMAT engine paths in the background.
    pub fn open_settings_dialog(
        &mut self,
        section: SettingsSection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.provider_settings_open = true;
        self.select_settings_section(section, window, cx);
        // Focus moves into the screen, so the keyboard does not stay behind it.
        if section == SettingsSection::Providers {
            self.provider_settings.update(cx, |settings, cx| {
                settings.focus_initial(window, cx);
            });
        } else {
            let close = self.provider_settings.read(cx).close_focus().clone();
            close.focus(window, cx);
        }
        self.provider_wiring
            .update(cx, |wiring, cx| wiring.reload(window, cx));
        self.check_gmat_engine(window, cx);
        cx.notify();
    }

    /// Shows `section` on the Settings screen and reads what it needs.
    pub(crate) fn select_settings_section(
        &mut self,
        section: SettingsSection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The keys typed for a provider do not stay behind when its section is left.
        if self.settings.section == SettingsSection::Providers && section != self.settings.section {
            self.provider_settings.update(cx, |settings, cx| {
                settings.clear_key_input(window, cx);
            });
        }
        self.settings.section = section;
        match section {
            SettingsSection::Permissions => self.agent_refresh_rows(cx),
            SettingsSection::Data => self.load_stored_data(cx),
            _ => {}
        }
        cx.notify();
    }

    /// Checks the GMAT engine paths on the background executor. The GMAT engine page shows the
    /// paths at once, and the result when the check ends.
    fn check_gmat_engine(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (host, engine) = match self.runner.as_ref() {
            Some(runner) => (
                runner.config.host_env.clone(),
                runner.config.engine_env.clone(),
            ),
            None => {
                let config = RunAppConfig::from_env();
                (config.host_env, config.engine_env)
            }
        };
        let found = self
            .runner
            .as_ref()
            .and_then(|runner| runner.install.as_ref());
        self.settings.engine = EngineView {
            install: install_row_text(found),
            install_found: matches!(found, Some(GmatInstall::Found(_))),
            host: host
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            engine: engine
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            status: None,
            plugins: std::mem::take(&mut self.settings.engine.plugins),
        };
        let bg = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            let (status, plugins) = bg
                .spawn(async move {
                    let status = validate_engine_config(host.as_ref(), engine.as_ref()).map(|_| ());
                    let plugins = engine
                        .as_ref()
                        .map(|path| startup_plugins(Path::new(path)))
                        .unwrap_or_default();
                    (status, plugins)
                })
                .await;
            let _ = this.update_in(cx, |this, _, cx| {
                this.settings.engine.status = Some(status);
                this.settings.engine.plugins = plugins;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn close_provider_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.provider_settings_open {
            return;
        }
        self.provider_settings_open = false;
        self.provider_settings.update(cx, |settings, cx| {
            settings.clear_key_input(window, cx);
        });
        // Focus goes back to the chat box, or to the work area when the agent panel is closed.
        if self.agent_panel_open() {
            self.agent_panel
                .update(cx, |panel, cx| panel.focus_composer(window, cx));
        } else {
            self.work_focus().clone().focus(window, cx);
        }
        cx.notify();
    }
}
