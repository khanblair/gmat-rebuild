//! App display settings, kept in `ui-settings.json` beside `settings.toml`. The provider file is
//! TOML and belongs to the provider store, so these settings have their own file. The settings
//! here are how a resource field shows its GMAT script name (always, or only on hover) and the
//! app theme (system, light or dark).

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use gpui_kit::{App, Context, Global, Subscription, Window, component::ThemeMode};

#[cfg(not(test))]
use crate::run_config::default_settings_path;
use crate::shell::MainWindow;

/// File name of the display settings, in the same folder as `settings.toml`.
const FILE_NAME: &str = "ui-settings.json";
/// JSON key of the script name setting.
const KEY_SCRIPT_NAMES: &str = "script_names";
/// JSON key of the theme setting.
const KEY_THEME: &str = "theme";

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

/// All display settings. Missing or unknown values fall back to the defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct UiSettings {
    pub(crate) script_names: ScriptNameDisplay,
    pub(crate) theme: ThemeChoice,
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
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|err| format!("{} is not valid JSON: {err}.", path.display()))?;
    let script_names = value
        .get(KEY_SCRIPT_NAMES)
        .and_then(serde_json::Value::as_str)
        .and_then(ScriptNameDisplay::from_key)
        .unwrap_or_default();
    let theme = value
        .get(KEY_THEME)
        .and_then(serde_json::Value::as_str)
        .and_then(ThemeChoice::from_key)
        .unwrap_or_default();
    Ok(UiSettings {
        script_names,
        theme,
    })
}

/// Writes the settings file, creating its folder when needed.
pub(crate) fn save(path: &Path, settings: UiSettings) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)
            .map_err(|err| format!("Could not create {}: {err}.", dir.display()))?;
    }
    let value = serde_json::json!({
        KEY_SCRIPT_NAMES: settings.script_names.key(),
        KEY_THEME: settings.theme.key(),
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

impl MainWindow {
    /// Sets how field script names show. The choice is saved in the background. A failed save
    /// shows a notice, and the choice stays for this session.
    pub(crate) fn set_script_name_display(
        &mut self,
        value: ScriptNameDisplay,
        cx: &mut Context<Self>,
    ) {
        self.resource_book.script_names = value;
        cx.notify();
        let settings = UiSettings {
            script_names: value,
            theme: self.resource_book.theme,
        };
        self.save_display_settings(settings, cx);
    }

    /// Sets the app theme at once, and saves it in the background like the script name setting.
    pub(crate) fn set_theme_choice(&mut self, choice: ThemeChoice, cx: &mut Context<Self>) {
        self.resource_book.theme = choice;
        apply_theme(choice, None, cx);
        cx.notify();
        let settings = UiSettings {
            script_names: self.resource_book.script_names,
            theme: choice,
        };
        self.save_display_settings(settings, cx);
    }

    /// Writes the display settings in the background. Nothing is written in tests.
    fn save_display_settings(&self, settings: UiSettings, cx: &mut Context<Self>) {
        let Some(path) = self.resource_book.ui_settings_path.clone() else {
            return;
        };
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let saved = bg.spawn(async move { save(&path, settings).is_ok() }).await;
            let _ = this.update(cx, |this, cx| this.report_display_save(saved, cx));
        })
        .detach();
    }

    fn report_display_save(&mut self, saved: bool, cx: &mut Context<Self>) {
        if !saved {
            self.set_notice("Could not save the display settings.", cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unique folder under the system temp folder, removed by the test that made it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(label: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let dir = std::env::temp_dir().join(format!(
                "gmat-ui-settings-{label}-{}-{nanos}",
                std::process::id()
            ));
            Self(dir)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        let folder = Folder::new("missing");
        let path = folder.0.join(FILE_NAME);
        assert_eq!(load(&path), Ok(UiSettings::default()));
        assert_eq!(
            UiSettings::default().script_names,
            ScriptNameDisplay::Always
        );
        assert_eq!(UiSettings::default().theme, ThemeChoice::System);
    }

    #[test]
    fn each_script_name_value_round_trips_through_the_file() {
        let folder = Folder::new("round");
        let path = folder.0.join(FILE_NAME);
        for value in [ScriptNameDisplay::Always, ScriptNameDisplay::OnHover] {
            let settings = UiSettings {
                script_names: value,
                theme: ThemeChoice::Dark,
            };
            save(&path, settings).expect("save");
            assert_eq!(load(&path), Ok(settings));
        }
    }

    #[test]
    fn each_theme_value_round_trips_through_the_file() {
        let folder = Folder::new("theme");
        let path = folder.0.join(FILE_NAME);
        for theme in ThemeChoice::ALL {
            let settings = UiSettings {
                script_names: ScriptNameDisplay::OnHover,
                theme,
            };
            save(&path, settings).expect("save");
            assert_eq!(load(&path), Ok(settings));
        }
    }

    #[test]
    fn an_unknown_script_name_value_falls_back_to_always() {
        let folder = Folder::new("unknown");
        fs::create_dir_all(&folder.0).expect("folder");
        let path = folder.0.join(FILE_NAME);
        fs::write(&path, "{\"script_names\": \"sometimes\"}").expect("write");
        assert_eq!(load(&path), Ok(UiSettings::default()));
    }

    #[test]
    fn an_unknown_theme_value_falls_back_to_system() {
        let folder = Folder::new("unknown-theme");
        fs::create_dir_all(&folder.0).expect("folder");
        let path = folder.0.join(FILE_NAME);
        fs::write(
            &path,
            "{\"theme\": \"purple\", \"script_names\": \"on-hover\"}",
        )
        .expect("write");
        let loaded = load(&path).expect("loads");
        assert_eq!(loaded.theme, ThemeChoice::System);
        assert_eq!(loaded.script_names, ScriptNameDisplay::OnHover);
    }

    #[test]
    fn saving_script_names_keeps_the_theme() {
        let folder = Folder::new("keeps-theme");
        let path = folder.0.join(FILE_NAME);
        save(
            &path,
            UiSettings {
                script_names: ScriptNameDisplay::Always,
                theme: ThemeChoice::Dark,
            },
        )
        .expect("save");
        let before = load(&path).expect("loads");
        save(
            &path,
            UiSettings {
                script_names: ScriptNameDisplay::OnHover,
                theme: before.theme,
            },
        )
        .expect("save");
        let after = load(&path).expect("loads");
        assert_eq!(after.theme, ThemeChoice::Dark);
        assert_eq!(after.script_names, ScriptNameDisplay::OnHover);
    }

    #[test]
    fn a_broken_file_is_an_error() {
        let folder = Folder::new("broken");
        fs::create_dir_all(&folder.0).expect("folder");
        let path = folder.0.join(FILE_NAME);
        fs::write(&path, "{not json").expect("write");
        let err = load(&path).expect_err("broken JSON is refused");
        assert!(err.contains(FILE_NAME), "{err}");
    }

    #[test]
    fn keys_match_the_script_name_choices() {
        assert_eq!(
            ScriptNameDisplay::from_key("always"),
            Some(ScriptNameDisplay::Always)
        );
        assert_eq!(
            ScriptNameDisplay::from_key("on-hover"),
            Some(ScriptNameDisplay::OnHover)
        );
        assert_eq!(ScriptNameDisplay::from_key("sometimes"), None);
    }

    #[test]
    fn keys_match_the_three_theme_choices() {
        assert_eq!(ThemeChoice::from_key("system"), Some(ThemeChoice::System));
        assert_eq!(ThemeChoice::from_key("light"), Some(ThemeChoice::Light));
        assert_eq!(ThemeChoice::from_key("dark"), Some(ThemeChoice::Dark));
        assert_eq!(ThemeChoice::from_key("purple"), None);
        let labels: Vec<&str> = ThemeChoice::ALL.iter().map(|c| c.label()).collect();
        assert_eq!(labels, ["System", "Light", "Dark"]);
    }

    #[test]
    fn only_system_or_no_choice_follows_the_appearance() {
        assert!(follows_appearance(None));
        assert!(follows_appearance(Some(ThemeChoice::System)));
        assert!(!follows_appearance(Some(ThemeChoice::Light)));
        assert!(!follows_appearance(Some(ThemeChoice::Dark)));
    }

    #[test]
    fn test_builds_have_no_default_path() {
        assert_eq!(default_path(), None);
    }
}
