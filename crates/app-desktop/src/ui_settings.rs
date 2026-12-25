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
use serde_json::{Map, Value};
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

/// What the settings file gave: the choices to use, and why some could not be read.
#[derive(Debug, Default)]
pub(crate) struct Saved {
    pub(crate) settings: UiSettings,
    /// For the Settings page. `None` when the file is missing or wholly read.
    pub(crate) problem: Option<String>,
}

/// Where a broken file goes: `ui-settings.broken.json`, then `-2`, and so on.
const ASIDE_NAME: &str = "ui-settings.broken";
const MAX_ASIDE_FILES: u32 = 100;

/// Reads the settings and says what could not be read. A file that cannot be read at all gives
/// the cautious choices: no update check and `ask` for new chats.
pub(crate) fn load_saved(path: &Path) -> Saved {
    let (settings, reason) = match read(path) {
        Ok((settings, bad)) if bad.is_empty() => {
            return Saved {
                settings,
                problem: None,
            };
        }
        Ok((settings, bad)) => {
            let reason = format!(
                "Some saved settings could not be read: {}. Each has a safe or default value.",
                bad.join(", ")
            );
            (settings, reason)
        }
        Err(reason) => {
            let reason = format!(
                "{reason} Safe values are in use: no update check at start, Ask for new chats, \
                 and every plugin on."
            );
            (cautious(), reason)
        }
    };
    Saved {
        settings,
        problem: Some(format!(
            "{reason} When a setting changes, the old file is kept beside the new one under a \
             name that starts with {ASIDE_NAME}."
        )),
    }
}

/// Reads the settings file. A missing file gives the defaults. A file that cannot be read or
/// parsed is an error. A single value that cannot be read gets its cautious or default value.
pub(crate) fn load(path: &Path) -> Result<UiSettings, String> {
    read(path).map(|(settings, _)| settings)
}

/// The defaults, with the choices that must not be guessed set the careful way.
fn cautious() -> UiSettings {
    UiSettings {
        check_updates: false,
        new_chat_mode: NewChatMode::Ask,
        ..UiSettings::default()
    }
}

/// The settings and the keys whose values could not be read.
fn read(path: &Path) -> Result<(UiSettings, Vec<&'static str>), String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Ok((UiSettings::default(), Vec::new()));
        }
        Err(err) => return Err(format!("Could not read {}: {err}.", path.display())),
    };
    let value: Value = serde_json::from_str(&text)
        .map_err(|err| format!("{} is not valid JSON: {err}.", path.display()))?;
    let Value::Object(map) = value else {
        return Err(format!("{} does not hold settings.", path.display()));
    };
    Ok(from_map(&map))
}

/// Reads one key at a time and remembers the keys that could not be read.
struct Keys<'a> {
    map: &'a Map<String, Value>,
    bad: Vec<&'static str>,
}

impl Keys<'_> {
    /// `default` for a missing key. `careful` for a value that cannot be read.
    fn get<T>(
        &mut self,
        key: &'static str,
        default: T,
        careful: T,
        parse: impl FnOnce(&Value) -> Option<T>,
    ) -> T {
        let Some(value) = self.map.get(key) else {
            return default;
        };
        parse(value).unwrap_or_else(|| {
            self.bad.push(key);
            careful
        })
    }

    /// A key whose careful value is its default.
    fn plain<T: Clone>(
        &mut self,
        key: &'static str,
        default: T,
        parse: impl FnOnce(&Value) -> Option<T>,
    ) -> T {
        self.get(key, default.clone(), default, parse)
    }

    /// The turned-off plugins. A list with an entry that cannot be used keeps the others.
    fn plugins(&mut self) -> Vec<String> {
        let Some(value) = self.map.get(KEY_PLUGINS_OFF) else {
            return Vec::new();
        };
        let list = value.as_array().map_or(&[][..], Vec::as_slice);
        let names: Vec<String> = list
            .iter()
            .filter_map(Value::as_str)
            .filter(|name| !name.is_empty() && name.len() <= MAX_PLUGIN_NAME)
            .take(MAX_PLUGINS_OFF)
            .map(str::to_owned)
            .collect();
        if !value.is_array() || names.len() < list.len() {
            self.bad.push(KEY_PLUGINS_OFF);
        }
        names
    }
}

fn from_map(map: &Map<String, Value>) -> (UiSettings, Vec<&'static str>) {
    let defaults = UiSettings::default();
    let careful = cautious();
    let mut keys = Keys {
        map,
        bad: Vec::new(),
    };
    let settings = UiSettings {
        script_names: keys.plain(KEY_SCRIPT_NAMES, defaults.script_names, |value| {
            value.as_str().and_then(ScriptNameDisplay::from_key)
        }),
        theme: keys.plain(KEY_THEME, defaults.theme, |value| {
            value.as_str().and_then(ThemeChoice::from_key)
        }),
        compact: keys.plain(KEY_DENSITY, false, |value| match value.as_str()? {
            "compact" => Some(true),
            "comfortable" => Some(false),
            _ => None,
        }),
        font_size: keys.plain(KEY_FONT_SIZE, defaults.font_size, |value| {
            let size = u8::try_from(value.as_u64()?).ok()?;
            FONT_SIZES.contains(&size).then_some(size)
        }),
        line_numbers: keys.plain(KEY_LINE_NUMBERS, defaults.line_numbers, Value::as_bool),
        thinking_rows: keys.plain(KEY_THINKING_ROWS, defaults.thinking_rows, Value::as_bool),
        new_chat_mode: keys.get(
            KEY_NEW_CHAT_MODE,
            defaults.new_chat_mode,
            careful.new_chat_mode,
            |value| value.as_str().and_then(NewChatMode::from_key),
        ),
        check_updates: keys.get(
            KEY_CHECK_UPDATES,
            defaults.check_updates,
            careful.check_updates,
            Value::as_bool,
        ),
        plugins_off: keys.plugins(),
    };
    (settings, keys.bad)
}

/// Writes the settings file through a temporary file, creating its folder when needed. A file
/// that could not be read is kept beside it first.
pub(crate) fn save(path: &Path, settings: &UiSettings) -> Result<(), String> {
    keep_broken_file(path)?;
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
    app_core::write_private_file(path, format!("{text}\n").as_bytes())
        .map_err(|err| format!("Could not write {}: {err}.", path.display()))
}

/// Gives a file that is not wholly read a second name, which the new file does not replace. An
/// earlier kept file is never overwritten.
fn keep_broken_file(path: &Path) -> Result<(), String> {
    let whole = match read(path) {
        Ok((_, bad)) => bad.is_empty(),
        Err(_) => fs::symlink_metadata(path).is_err(),
    };
    if whole {
        return Ok(());
    }
    let fail = |err: std::io::Error| {
        format!(
            "Nothing was saved: the old settings file could not be kept ({}): {err}.",
            path.display()
        )
    };
    for number in 1..=MAX_ASIDE_FILES {
        let name = if number == 1 {
            format!("{ASIDE_NAME}.json")
        } else {
            format!("{ASIDE_NAME}-{number}.json")
        };
        match fs::hard_link(path, path.with_file_name(name)) {
            Ok(()) => return Ok(()),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
            Err(err) => return Err(fail(err)),
        }
    }
    Err(fail(std::io::Error::from(ErrorKind::AlreadyExists)))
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
