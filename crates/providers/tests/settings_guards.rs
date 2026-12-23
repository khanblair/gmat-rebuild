//! Error text, key-shaped values, failed writes and load-time checks for `settings.toml`.

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use providers::{
    ProviderKind, ProviderSettings, SettingsDocument, SettingsError, SettingsStore,
    validate_base_url,
};

/// A fresh folder under the system temp dir, removed when the guard drops.
struct TempRoot(PathBuf);

impl TempRoot {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "providers-guards-{name}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp root");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        // A read-only folder needs its mode restored before it can be removed.
        let _ = fs::set_permissions(&self.0, Permissions::from_mode(0o700));
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn provider(id: &str, model: &str) -> ProviderSettings {
    ProviderSettings {
        id: id.to_string(),
        kind: ProviderKind::OpenAi,
        base_url: None,
        default_model: model.to_string(),
        thinking_effort: providers::ThinkingEffort::Default,
    }
}

fn mode_of(path: &Path) -> u32 {
    fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("read folder")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn key_shaped_kind_value_is_not_echoed_in_the_error() {
    let root = TempRoot::new("kind-echo");
    let path = root.path().join("settings.toml");
    let secret = "sk-kind-value-secret-666";
    fs::write(
        &path,
        format!("[[providers]]\nid = \"cloud\"\nkind = \"{secret}\"\ndefault_model = \"m\"\n"),
    )
    .expect("seed");

    let err = SettingsStore::new(&path)
        .load()
        .expect_err("unknown kind must be refused");
    let shown = format!("{err} | {err:?}");
    assert!(
        !shown.contains(secret),
        "error must not hold the value: {shown}"
    );
    assert!(
        shown.contains("settings.toml"),
        "error must name the file: {shown}"
    );
}

#[test]
fn broken_toml_error_gives_a_line_and_no_file_text() {
    let root = TempRoot::new("toml-line");
    let path = root.path().join("settings.toml");
    let secret = "sk-broken-toml-secret-777";
    fs::write(
        &path,
        format!("selected = \"ok\"\nsecret_line = \"{secret}\n"),
    )
    .expect("seed");

    let err = SettingsStore::new(&path)
        .load()
        .expect_err("broken TOML must fail");
    let shown = format!("{err} | {err:?}");
    assert!(
        !shown.contains(secret),
        "error must not hold file text: {shown}"
    );
    assert!(shown.contains("line"), "error should give a line: {shown}");
}

#[test]
fn sk_prefixed_id_or_model_is_refused_on_save_and_load() {
    let root = TempRoot::new("sk-prefix");
    let path = root.path().join("settings.toml");
    let store = SettingsStore::new(&path);

    let id_doc = SettingsDocument {
        selected: None,
        providers: vec![provider("sk-abc123", "model-a")],
    };
    let err = store.save(&id_doc).expect_err("sk- id must be refused");
    assert!(!err.to_string().contains("sk-abc123"), "{err}");

    let model_doc = SettingsDocument {
        selected: None,
        providers: vec![provider("cloud", "SK-model-999")],
    };
    let err = store
        .save(&model_doc)
        .expect_err("sk- model must be refused");
    assert!(!err.to_string().contains("SK-model-999"), "{err}");
    assert!(!path.exists(), "refused saves must write nothing");

    fs::write(
        &path,
        "[[providers]]\nid = \"sk-loaded-id\"\nkind = \"open_ai\"\ndefault_model = \"m\"\n",
    )
    .expect("seed");
    let err = store.load().expect_err("sk- id on load must be refused");
    assert!(!err.to_string().contains("sk-loaded-id"), "{err}");
}

#[test]
fn save_into_read_only_folder_keeps_old_file_and_leaves_no_temp() {
    let root = TempRoot::new("read-only");
    let folder = root.path().join("app");
    fs::create_dir(&folder).expect("folder");
    let path = folder.join("settings.toml");
    let old = "selected = \"cloud\"\n\n[[providers]]\nid = \"cloud\"\nkind = \"anthropic\"\ndefault_model = \"m\"\n";
    fs::write(&path, old).expect("seed old file");
    fs::set_permissions(&folder, Permissions::from_mode(0o500)).expect("lock folder");

    let result = SettingsStore::new(&path).save(&SettingsDocument {
        selected: None,
        providers: vec![provider("fresh", "m")],
    });

    fs::set_permissions(&folder, Permissions::from_mode(0o700)).expect("unlock folder");
    assert!(
        matches!(result, Err(SettingsError::Io { .. })),
        "save into a read-only folder must fail: {result:?}"
    );
    assert_eq!(fs::read_to_string(&path).expect("old file"), old);
    assert_eq!(names_in(&folder), vec!["settings.toml".to_string()]);
}

#[test]
fn directory_at_the_file_path_is_an_io_error_on_load() {
    let root = TempRoot::new("is-dir");
    let path = root.path().join("settings.toml");
    fs::create_dir(&path).expect("directory in place of file");

    let err = SettingsStore::new(&path)
        .load()
        .expect_err("a directory is not a settings file");
    assert!(
        matches!(err, SettingsError::Io { action: "read", .. }),
        "expected Io, got {err:?}"
    );
    assert!(err.to_string().contains("settings.toml"), "{err}");
}

#[test]
fn save_over_a_0644_file_leaves_it_0600() {
    let root = TempRoot::new("mode-replace");
    let path = root.path().join("settings.toml");
    fs::write(&path, "[ui]\ntheme = \"dark\"\n").expect("seed");
    fs::set_permissions(&path, Permissions::from_mode(0o644)).expect("make public");
    assert_eq!(mode_of(&path), 0o644);

    SettingsStore::new(&path)
        .save(&SettingsDocument {
            selected: None,
            providers: vec![provider("cloud", "m")],
        })
        .expect("save");

    assert_eq!(mode_of(&path), 0o600, "saved file must be private");
    let text = fs::read_to_string(&path).expect("read back");
    assert!(text.contains("[ui]"), "unrelated table kept: {text}");
}

#[test]
fn duplicate_ids_on_load_are_refused() {
    let root = TempRoot::new("dupe-load");
    let path = root.path().join("settings.toml");
    fs::write(
        &path,
        "[[providers]]\nid = \"same\"\nkind = \"open_ai\"\ndefault_model = \"m\"\n\n[[providers]]\nid = \"same\"\nkind = \"gemini\"\ndefault_model = \"m\"\n",
    )
    .expect("seed");

    let err = SettingsStore::new(&path)
        .load()
        .expect_err("duplicate ids must be refused");
    assert!(matches!(err, SettingsError::Invalid { .. }), "{err:?}");
}

#[test]
fn selection_naming_no_provider_is_refused_on_load() {
    let root = TempRoot::new("dangling-load");
    let path = root.path().join("settings.toml");
    fs::write(
        &path,
        "selected = \"ghost\"\n\n[[providers]]\nid = \"cloud\"\nkind = \"anthropic\"\ndefault_model = \"m\"\n",
    )
    .expect("seed");

    let err = SettingsStore::new(&path)
        .load()
        .expect_err("dangling selection must be refused");
    assert!(matches!(err, SettingsError::Invalid { .. }), "{err:?}");
    assert!(!err.to_string().contains("ghost"), "{err}");
}

#[test]
fn query_and_fragment_are_refused_by_the_url_check_itself() {
    assert!(validate_base_url("https://api.example.com/v1?key=x").is_err());
    assert!(validate_base_url("https://api.example.com/v1#frag").is_err());
    assert!(validate_base_url("http://127.0.0.1:8080/v1?a=b").is_err());
    assert!(validate_base_url("https://api.example.com/v1").is_ok());
}
