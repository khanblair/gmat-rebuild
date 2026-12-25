//! App settings, kept in `ui-settings.json` beside `settings.toml`. The provider file is TOML and
//! belongs to the provider store, so these settings have their own file. `settings_apply.rs`
//! applies them to the window and saves a change.
//!
//! The permission mode is not kept here: `app-core` remembers it in its own checked file. The only
//! mode choice here is whether a new chat goes back to `ask`, so this file can never turn
//! `bypass` on. The thinking effort stays in `settings.toml`, where the chat box saves it.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use gpui_kit::{App, Context, Global, Subscription, Window, component::ThemeMode};
use serde_json::Value;
use ui::kit::DisplayPrefs;

#[cfg(not(test))]
use crate::run_config::default_settings_path;
use crate::shell::MainWindow;

/// File name of the display settings, in the same folder as `settings.toml`.
const FILE_NAME: &str = "ui-settings.json";
/// JSON key of the script name setting.
const KEY_SCRIPT_NAMES: &str = "script_names";
/// JSON key of the theme setting.
const KEY_THEME: &str = "theme";
const KEY_DENSITY: &str = "density";
const KEY_FONT_SIZE: &str = "script_font_size";
const KEY_LINE_NUMBERS: &str = "line_numbers";
const KEY_THINKING_ROWS: &str = "thinking_rows";
const KEY_NEW_CHAT_MODE: &str = "new_chat_mode";
const KEY_CHECK_UPDATES: &str = "check_updates";
const KEY_PLUGINS_OFF: &str = "plugins_off";

/// The script font sizes on offer, in points.
pub(crate) const FONT_SIZES: [u8; 3] = [12, 13, 14];
const DEFAULT_FONT_SIZE: u8 = 13;
/// Most turned-off plugin names read from the file, and the longest name kept.
const MAX_PLUGINS_OFF: usize = 64;
const MAX_PLUGIN_NAME: usize = 128;

/// When a resource field shows its GMAT script name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ScriptNameDisplay {
    /// Shown beside every field label. The default.
    #[default]
    Always,
    /// Shown only while the pointer is over the field.
    OnHover,
}

impl ScriptNameDisplay {
    /// The value stored in the file, and the value the Settings dropdown uses.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::OnHover => "on-hover",
        }
    }

    /// Reads a stored value. An unknown value gives `None`.
    pub(crate) fn from_key(key: &str) -> Option<Self> {
        match key {
            "always" => Some(Self::Always),
            "on-hover" => Some(Self::OnHover),
            _ => None,
        }
    }
}

/// The app theme. `System` follows macOS light or dark. The default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    /// Every choice, in the order the dropdown lists them.
    pub(crate) const ALL: [ThemeChoice; 3] =
        [ThemeChoice::System, ThemeChoice::Light, ThemeChoice::Dark];

    /// The value stored in the file, and the value the Settings dropdown uses.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// The text shown in the dropdown.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    /// Reads a stored value. An unknown value gives `None`.
    pub(crate) fn from_key(key: &str) -> Option<Self> {
        match key {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

/// The permission mode a new chat starts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum NewChatMode {
    /// The mode in use stays, as it always did. The default.
    #[default]
    Keep,
    /// Each new chat, and the first one at start, goes back to `ask`.
    Ask,
}

impl NewChatMode {
    pub(crate) const ALL: [NewChatMode; 2] = [NewChatMode::Keep, NewChatMode::Ask];

    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Ask => "ask",
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Keep => "Keep the current mode",
            Self::Ask => "Ask",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.key() == key)
    }
}

/// All app settings of this file. Missing or unknown values fall back to the defaults, so a file
/// from an older version still loads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UiSettings {
    pub(crate) script_names: ScriptNameDisplay,
    pub(crate) theme: ThemeChoice,
    /// Compact density: lower outline rows.
    pub(crate) compact: bool,
    pub(crate) font_size: u8,
    pub(crate) line_numbers: bool,
    pub(crate) thinking_rows: bool,
    pub(crate) new_chat_mode: NewChatMode,
    pub(crate) check_updates: bool,
    /// Engine plugins the user turned off, by the name on their `PLUGIN` line.
    pub(crate) plugins_off: Vec<String>,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            script_names: ScriptNameDisplay::default(),
            theme: ThemeChoice::default(),
            compact: false,
            font_size: DEFAULT_FONT_SIZE,
            line_numbers: true,
            thinking_rows: true,
            new_chat_mode: NewChatMode::default(),
            check_updates: true,
            plugins_off: Vec::new(),
        }
    }
}

impl UiSettings {
    /// The display choices components read while they render.
    pub(crate) fn display_prefs(&self) -> DisplayPrefs {
        DisplayPrefs {
            compact: self.compact,
            editor_font_size: f32::from(self.font_size),
            line_numbers: self.line_numbers,
            thinking_rows: self.thinking_rows,
        }
    }
}

/// The theme the user chose. The appearance watcher reads it to decide whether to follow macOS.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ThemePreference(pub(crate) ThemeChoice);

impl Global for ThemePreference {}

/// The default file path, or `None` when the home folder is unknown. Tests never use the real
/// home file: in test builds this is `None`, and a test sets its own path.
#[cfg(not(test))]
pub(crate) fn default_path() -> Option<PathBuf> {
    let settings = default_settings_path().ok()?;
    settings.parent().map(|dir| dir.join(FILE_NAME))
}

#[cfg(test)]
pub(crate) fn default_path() -> Option<PathBuf> {
    None
}

/// Reads the settings file. A missing file gives the defaults. A file that cannot be read or
/// parsed is an error, and the caller keeps the defaults.
pub(crate) fn load(path: &Path) -> Result<UiSettings, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(UiSettings::default()),
        Err(err) => return Err(format!("Could not read {}: {err}.", path.display())),
    };
    let value: Value = serde_json::from_str(&text)
        .map_err(|err| format!("{} is not valid JSON: {err}.", path.display()))?;
    Ok(from_value(&value))
}

fn from_value(value: &Value) -> UiSettings {
    let defaults = UiSettings::default();
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    let flag =
        |key: &str, default: bool| value.get(key).and_then(Value::as_bool).unwrap_or(default);
    let font_size = value
        .get(KEY_FONT_SIZE)
        .and_then(Value::as_u64)
        .and_then(|size| u8::try_from(size).ok())
        .filter(|size| FONT_SIZES.contains(size))
        .unwrap_or(defaults.font_size);
    UiSettings {
        script_names: text(KEY_SCRIPT_NAMES)
            .and_then(ScriptNameDisplay::from_key)
            .unwrap_or_default(),
        theme: text(KEY_THEME)
            .and_then(ThemeChoice::from_key)
            .unwrap_or_default(),
        compact: text(KEY_DENSITY) == Some("compact"),
        font_size,
        line_numbers: flag(KEY_LINE_NUMBERS, defaults.line_numbers),
        thinking_rows: flag(KEY_THINKING_ROWS, defaults.thinking_rows),
        new_chat_mode: text(KEY_NEW_CHAT_MODE)
            .and_then(NewChatMode::from_key)
            .unwrap_or_default(),
        check_updates: flag(KEY_CHECK_UPDATES, defaults.check_updates),
        plugins_off: plugin_names(value.get(KEY_PLUGINS_OFF)),
    }
}

fn plugin_names(value: Option<&Value>) -> Vec<String> {
    let Some(list) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(Value::as_str)
        .filter(|name| !name.is_empty() && name.len() <= MAX_PLUGIN_NAME)
        .take(MAX_PLUGINS_OFF)
        .map(str::to_owned)
        .collect()
}

/// Writes the settings file, creating its folder when needed.
pub(crate) fn save(path: &Path, settings: &UiSettings) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)
            .map_err(|err| format!("Could not create {}: {err}.", dir.display()))?;
    }
    let density = if settings.compact {
        "compact"
    } else {
        "comfortable"
    };
    let value = serde_json::json!({
        KEY_SCRIPT_NAMES: settings.script_names.key(),
        KEY_THEME: settings.theme.key(),
        KEY_DENSITY: density,
        KEY_FONT_SIZE: settings.font_size,
        KEY_LINE_NUMBERS: settings.line_numbers,
        KEY_THINKING_ROWS: settings.thinking_rows,
        KEY_NEW_CHAT_MODE: settings.new_chat_mode.key(),
        KEY_CHECK_UPDATES: settings.check_updates,
        KEY_PLUGINS_OFF: settings.plugins_off,
    });
    let text = serde_json::to_string_pretty(&value)
        .map_err(|err| format!("Could not encode the display settings: {err}."))?;
    fs::write(path, format!("{text}\n"))
        .map_err(|err| format!("Could not write {}: {err}.", path.display()))
}

/// Applies a theme choice at once. `System` follows the window or macOS appearance.
pub(crate) fn apply_theme(choice: ThemeChoice, window: Option<&mut Window>, cx: &mut App) {
    cx.set_global(ThemePreference(choice));
    match choice {
        ThemeChoice::System => ui::sync_system_theme(window, cx),
        ThemeChoice::Light => ui::apply_theme_mode(ThemeMode::Light, window, cx),
        ThemeChoice::Dark => ui::apply_theme_mode(ThemeMode::Dark, window, cx),
    }
}

/// Applies the theme stored in the settings file at start. A missing or broken file means System.
fn apply_saved_theme(window: &mut Window, cx: &mut App) {
    let choice = default_path()
        .as_deref()
        .and_then(|path| load(path).ok())
        .map(|settings| settings.theme)
        .unwrap_or_default();
    apply_theme(choice, Some(window), cx);
}

/// True when a change of macOS appearance should change the theme. Only System follows it.
/// With no choice saved yet, the app follows the system, as it always did.
pub(crate) fn follows_appearance(preference: Option<ThemeChoice>) -> bool {
    matches!(preference, None | Some(ThemeChoice::System))
}

/// Applies the saved theme, then follows macOS between light and dark while it is System.
pub(crate) fn start_appearance(window: &mut Window, cx: &mut Context<MainWindow>) -> Subscription {
    apply_saved_theme(window, cx);
    window.observe_window_appearance(|window, cx| {
        let preference = cx.try_global::<ThemePreference>().map(|pref| pref.0);
        if follows_appearance(preference) {
            ui::sync_system_theme(Some(window), cx);
        }
    })
}

#[cfg(test)]
#[path = "ui_settings_tests.rs"]
mod tests;
