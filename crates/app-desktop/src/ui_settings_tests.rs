//! Tests of the app settings file.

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
            ..UiSettings::default()
        };
        save(&path, &settings).expect("save");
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
            ..UiSettings::default()
        };
        save(&path, &settings).expect("save");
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
        &UiSettings {
            theme: ThemeChoice::Dark,
            ..UiSettings::default()
        },
    )
    .expect("save");
    let before = load(&path).expect("loads");
    save(
        &path,
        &UiSettings {
            script_names: ScriptNameDisplay::OnHover,
            theme: before.theme,
            ..UiSettings::default()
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

#[test]
fn a_file_from_an_older_version_still_loads() {
    let folder = Folder::new("old");
    fs::create_dir_all(&folder.0).expect("folder");
    let path = folder.0.join(FILE_NAME);
    fs::write(
        &path,
        "{\"script_names\": \"on-hover\", \"theme\": \"dark\"}",
    )
    .expect("write");
    let expected = UiSettings {
        script_names: ScriptNameDisplay::OnHover,
        theme: ThemeChoice::Dark,
        ..UiSettings::default()
    };
    assert_eq!(load(&path), Ok(expected.clone()));
    assert_eq!(expected.font_size, 13);
    assert!(expected.line_numbers && expected.thinking_rows && expected.check_updates);
    assert!(!expected.compact && expected.plugins_off.is_empty());
    assert_eq!(expected.new_chat_mode, NewChatMode::Keep);
}

#[test]
fn every_setting_round_trips_through_the_file() {
    let folder = Folder::new("every");
    let path = folder.0.join(FILE_NAME);
    for font_size in FONT_SIZES {
        let settings = UiSettings {
            script_names: ScriptNameDisplay::OnHover,
            theme: ThemeChoice::Light,
            compact: true,
            font_size,
            line_numbers: false,
            thinking_rows: false,
            new_chat_mode: NewChatMode::Ask,
            check_updates: false,
            plugins_off: vec!["libEKF".to_owned(), "libGmatEstimation".to_owned()],
        };
        save(&path, &settings).expect("save");
        assert_eq!(load(&path), Ok(settings));
    }
}

#[test]
fn a_bad_value_gives_that_setting_its_default() {
    let folder = Folder::new("bad-values");
    fs::create_dir_all(&folder.0).expect("folder");
    let path = folder.0.join(FILE_NAME);
    fs::write(
        &path,
        "{\"script_font_size\": 40, \"line_numbers\": \"no\", \"density\": 3, \
         \"plugins_off\": [\"libEKF\", 7, \"\"], \"check_updates\": false}",
    )
    .expect("write");
    let loaded = load(&path).expect("loads");
    assert_eq!(loaded.font_size, 13);
    assert!(loaded.line_numbers);
    assert!(!loaded.compact);
    assert!(!loaded.check_updates);
    assert_eq!(loaded.plugins_off, ["libEKF"]);
}

#[test]
fn the_file_can_never_name_a_mode_that_asks_less() {
    let folder = Folder::new("mode");
    fs::create_dir_all(&folder.0).expect("folder");
    let path = folder.0.join(FILE_NAME);
    for mode in ["bypass", "auto", "read-only", "plan"] {
        fs::write(&path, format!("{{\"new_chat_mode\": \"{mode}\"}}")).expect("write");
        let loaded = load(&path).expect("loads");
        // A value that cannot be read gives the careful choice.
        assert_eq!(loaded.new_chat_mode, NewChatMode::Ask, "{mode}");
    }
}

#[test]
fn display_choices_reach_the_components() {
    let settings = UiSettings {
        compact: true,
        font_size: 14,
        line_numbers: false,
        thinking_rows: false,
        ..UiSettings::default()
    };
    let prefs = settings.display_prefs();
    assert!(prefs.compact && !prefs.line_numbers && !prefs.thinking_rows);
    assert!((prefs.editor_font_size - 14.0).abs() < f32::EPSILON);
    assert_eq!(
        UiSettings::default().display_prefs(),
        ui::kit::DisplayPrefs::default()
    );
}

#[test]
fn a_broken_file_is_kept_aside_when_a_setting_is_saved() {
    let folder = Folder::new("aside");
    fs::create_dir_all(&folder.0).expect("folder");
    let path = folder.0.join(FILE_NAME);
    fs::write(&path, "{not json").expect("write");
    save(&path, &UiSettings::default()).expect("save");
    assert_eq!(load(&path), Ok(UiSettings::default()));
    let kept = fs::read_dir(&folder.0)
        .expect("list")
        .filter_map(Result::ok)
        .filter_map(|entry| fs::read_to_string(entry.path()).ok())
        .any(|text| text == "{not json");
    assert!(kept, "the broken text is still on disk");
}

#[test]
fn a_value_that_cannot_be_read_gives_the_cautious_choice() {
    let folder = Folder::new("cautious");
    fs::create_dir_all(&folder.0).expect("folder");
    let path = folder.0.join(FILE_NAME);
    fs::write(
        &path,
        "{\"check_updates\": \"false\", \"new_chat_mode\": 3}",
    )
    .expect("write");
    let loaded = load(&path).expect("loads");
    assert!(!loaded.check_updates);
    assert_eq!(loaded.new_chat_mode, NewChatMode::Ask);
}
