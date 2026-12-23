//! App display settings, kept in `ui-settings.json` beside `settings.toml`. The provider file is
//! TOML and belongs to the provider store, so these settings have their own file. The setting
//! here is how a resource field shows its GMAT script name: always, or only on hover.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use gpui_kit::{Context, Window};

#[cfg(not(test))]
use crate::run_config::default_settings_path;
use crate::shell::MainWindow;

/// File name of the display settings, in the same folder as `settings.toml`.
const FILE_NAME: &str = "ui-settings.json";
/// JSON key of the script name setting.
const KEY_SCRIPT_NAMES: &str = "script_names";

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
    /// The value stored in the file.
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

    /// The button label in the settings overlay.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Always => "Always",
            Self::OnHover => "On hover",
        }
    }
}

/// All display settings. Missing or unknown values fall back to the defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct UiSettings {
    pub(crate) script_names: ScriptNameDisplay,
}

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
    Ok(UiSettings { script_names })
}

/// Writes the settings file, creating its folder when needed.
pub(crate) fn save(path: &Path, settings: UiSettings) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)
            .map_err(|err| format!("Could not create {}: {err}.", dir.display()))?;
    }
    let value = serde_json::json!({ KEY_SCRIPT_NAMES: settings.script_names.key() });
    let text = serde_json::to_string_pretty(&value)
        .map_err(|err| format!("Could not encode the display settings: {err}."))?;
    fs::write(path, format!("{text}\n"))
        .map_err(|err| format!("Could not write {}: {err}.", path.display()))
}

impl MainWindow {
    /// Sets how field script names show. The choice is saved in the background. A failed save
    /// shows a notice, and the choice stays for this session.
    pub(crate) fn set_script_name_display(
        &mut self,
        value: ScriptNameDisplay,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.resource_book.script_names = value;
        cx.notify();
        let Some(path) = self.resource_book.ui_settings_path.clone() else {
            return;
        };
        let settings = UiSettings {
            script_names: value,
        };
        let bg = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            let saved = bg.spawn(async move { save(&path, settings).is_ok() }).await;
            let _ = this.update_in(cx, |this, _, cx| this.report_display_save(saved, cx));
        })
        .detach();
    }

    fn report_display_save(&mut self, saved: bool, cx: &mut Context<Self>) {
        if !saved {
            self.set_notice("Could not save the display setting.", cx);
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
    fn a_missing_file_gives_the_default_always() {
        let folder = Folder::new("missing");
        let path = folder.0.join(FILE_NAME);
        assert_eq!(load(&path), Ok(UiSettings::default()));
        assert_eq!(
            UiSettings::default().script_names,
            ScriptNameDisplay::Always
        );
    }

    #[test]
    fn each_value_round_trips_through_the_file() {
        let folder = Folder::new("round");
        let path = folder.0.join(FILE_NAME);
        for value in [ScriptNameDisplay::Always, ScriptNameDisplay::OnHover] {
            let settings = UiSettings {
                script_names: value,
            };
            save(&path, settings).expect("save");
            assert_eq!(load(&path), Ok(settings));
        }
    }

    #[test]
    fn an_unknown_value_falls_back_to_always() {
        let folder = Folder::new("unknown");
        fs::create_dir_all(&folder.0).expect("folder");
        let path = folder.0.join(FILE_NAME);
        fs::write(&path, "{\"script_names\": \"sometimes\"}").expect("write");
        assert_eq!(load(&path), Ok(UiSettings::default()));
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
    fn labels_and_keys_match_the_two_choices() {
        assert_eq!(
            ScriptNameDisplay::from_key("always"),
            Some(ScriptNameDisplay::Always)
        );
        assert_eq!(
            ScriptNameDisplay::from_key("on-hover"),
            Some(ScriptNameDisplay::OnHover)
        );
        assert_eq!(ScriptNameDisplay::OnHover.label(), "On hover");
        assert_eq!(ScriptNameDisplay::Always.label(), "Always");
    }

    #[test]
    fn test_builds_have_no_default_path() {
        assert_eq!(default_path(), None);
    }
}
