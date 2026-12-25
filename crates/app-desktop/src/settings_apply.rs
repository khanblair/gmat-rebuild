//! Applies the saved settings to the window, at start and at once on each change, and saves them.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use gpui_kit::{App, Context};
use ui::components::{AgentPanelEvent, PermissionMode, ThinkingEffort};

use crate::agent_chat::core_thinking;
use crate::provider_settings_store::{ProviderStorage, save_thinking_effort};

use crate::shell::MainWindow;
use crate::ui_settings::{
    self, NewChatMode, ScriptNameDisplay, ThemeChoice, UiSettings, apply_theme,
};

/// Keeps background saves in order: a save that starts late never replaces a newer one.
#[derive(Clone, Debug, Default)]
pub(crate) struct SaveOrder {
    newest: u64,
    written: Arc<Mutex<u64>>,
}

impl SaveOrder {
    /// The number of the next save.
    fn next(&mut self) -> u64 {
        self.newest += 1;
        self.newest
    }

    /// Writes save number `seq`, unless a newer one is already on disk. Blocking.
    fn write(
        written: &Mutex<u64>,
        seq: u64,
        path: &Path,
        settings: &UiSettings,
    ) -> Result<(), String> {
        let mut last = written.lock().unwrap_or_else(PoisonError::into_inner);
        if seq < *last {
            return Ok(());
        }
        ui_settings::save(path, settings)?;
        *last = seq;
        Ok(())
    }
}

/// Puts the display choices where components read them, and redraws.
fn apply_display(settings: &UiSettings, cx: &mut App) {
    cx.set_global(settings.display_prefs());
    cx.refresh_windows();
}

impl MainWindow {
    /// Applies the saved settings once the window exists.
    pub(crate) fn schedule_settings_start(cx: &mut Context<Self>) {
        let shell = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = shell.update(cx, |this, cx| this.start_settings(cx));
        });
    }

    /// Applies the settings read at start. The theme is applied by the appearance watcher.
    fn start_settings(&mut self, cx: &mut Context<Self>) {
        apply_display(&self.settings.prefs, cx);
        self.apply_new_chat_defaults(cx);
    }

    /// The hook for a new chat: the first one at start, and each one the chat panel begins.
    /// Call it after the chat is cleared. The thinking effort needs nothing here: the chat reads
    /// the saved effort before each message.
    pub(crate) fn apply_new_chat_defaults(&mut self, cx: &mut Context<Self>) {
        if self.settings.prefs.new_chat_mode != NewChatMode::Ask
            || self.agent.mode == PermissionMode::Ask
        {
            return;
        }
        self.choose_permission_mode(PermissionMode::Ask, cx);
    }

    /// Changes the permission mode as the chat's mode menu does.
    pub(crate) fn choose_permission_mode(&mut self, mode: PermissionMode, cx: &mut Context<Self>) {
        if self.open_mission_session().is_none() {
            self.remember_mode_without_mission(mode, cx);
        }
        self.agent_panel.update(cx, |_, cx| {
            cx.emit(AgentPanelEvent::ModeChanged { mode });
        });
    }

    /// With no mission there is no session to remember the mode, so the window writes the mode
    /// file itself. It is one small file, written at once so two clicks keep their order.
    pub(crate) fn remember_mode_without_mission(
        &mut self,
        mode: PermissionMode,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = &self.settings.mode_file else {
            return;
        };
        let mode = match mode {
            PermissionMode::Bypass => app_core::permissions::PermissionMode::Bypass,
            _ => app_core::permissions::PermissionMode::Ask,
        };
        if let Err(err) = app_core::mode_store::save(path, mode) {
            self.set_notice(
                format!("The permission mode could not be saved: {err}."),
                cx,
            );
        }
    }

    /// Saves the thinking effort beside the provider settings, then shows the saved value in
    /// the chat box's menu, which the settings read.
    pub(crate) fn choose_thinking_effort(
        &mut self,
        effort: ThinkingEffort,
        cx: &mut Context<Self>,
    ) {
        let Some(storage) = cx.try_global::<ProviderStorage>().cloned() else {
            self.set_notice("Provider settings storage is not set up.", cx);
            return;
        };
        let saved = core_thinking(effort);
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let result = bg
                .spawn(async move { save_thinking_effort(&storage, saved) })
                .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(()) => this.agent_load_thinking_effort(cx),
                Err(message) => this.set_notice(message, cx),
            });
        })
        .detach();
    }

    /// Changes settings, applies the change to the window at once, and saves it.
    pub(crate) fn change_settings(
        &mut self,
        change: impl FnOnce(&mut UiSettings),
        cx: &mut Context<Self>,
    ) {
        let before = self.settings.prefs.clone();
        change(&mut self.settings.prefs);
        if self.settings.prefs.display_prefs() != before.display_prefs() {
            apply_display(&self.settings.prefs, cx);
        }
        cx.notify();
        self.save_settings(cx);
    }

    /// Sets how field script names show.
    pub(crate) fn set_script_name_display(
        &mut self,
        value: ScriptNameDisplay,
        cx: &mut Context<Self>,
    ) {
        self.resource_book.script_names = value;
        cx.notify();
        self.save_settings(cx);
    }

    /// Sets the app theme at once.
    pub(crate) fn set_theme_choice(&mut self, choice: ThemeChoice, cx: &mut Context<Self>) {
        self.resource_book.theme = choice;
        apply_theme(choice, None, cx);
        cx.notify();
        self.save_settings(cx);
    }

    /// Everything the settings file holds, as the window has it now.
    pub(crate) fn current_settings(&self) -> UiSettings {
        UiSettings {
            script_names: self.resource_book.script_names,
            theme: self.resource_book.theme,
            ..self.settings.prefs.clone()
        }
    }

    /// Writes the settings in the background. Nothing is written in tests without a path.
    fn save_settings(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.resource_book.ui_settings_path.clone() else {
            return;
        };
        let settings = self.current_settings();
        let seq = self.settings.saves.next();
        let written = Arc::clone(&self.settings.saves.written);
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let saved = bg
                .spawn(async move { SaveOrder::write(&written, seq, &path, &settings) })
                .await;
            if let Err(reason) = saved {
                let _ = this.update(cx, |this, cx| this.set_notice(reason, cx));
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_late_older_save_does_not_replace_a_newer_one() {
        let folder = std::env::temp_dir().join(format!("gmat-save-order-{}", std::process::id()));
        let path = folder.join("ui-settings.json");
        let mut order = SaveOrder::default();
        let older = order.next();
        let newer = order.next();
        let compact = UiSettings {
            compact: true,
            ..UiSettings::default()
        };
        SaveOrder::write(&order.written, newer, &path, &compact).expect("newer");
        SaveOrder::write(&order.written, older, &path, &UiSettings::default()).expect("older");
        assert_eq!(ui_settings::load(&path), Ok(compact));
        let _ = fs::remove_dir_all(&folder);
    }
}
