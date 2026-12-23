//! `settings.toml` store: missing, broken, symlinked, secret-bearing and invalid files.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use providers::{
    ProviderKind, ProviderSettings, SettingsDocument, SettingsError, SettingsStore, validate_id,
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
            "providers-settings-{name}-{}-{nanos}",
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
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn provider(id: &str, kind: ProviderKind, base_url: Option<&str>) -> ProviderSettings {
    ProviderSettings {
        id: id.to_string(),
        kind,
        base_url: base_url.map(str::to_string),
        default_model: "model-a".to_string(),
        thinking_effort: providers::ThinkingEffort::Default,
    }
}

fn sample_doc() -> SettingsDocument {
    SettingsDocument {
        selected: Some("local".to_string()),
        providers: vec![
            provider("cloud", ProviderKind::Anthropic, None),
            provider(
                "local",
                ProviderKind::OpenAi,
                Some("http://127.0.0.1:11434/v1"),
            ),
        ],
    }
}

fn mode_of(path: &Path) -> u32 {
    fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

#[test]
fn missing_file_loads_as_empty_and_is_not_created() {
    let root = TempRoot::new("missing");
    let path = root.path().join("settings.toml");
    let store = SettingsStore::new(&path);

    assert_eq!(
        store.load().expect("empty load"),
        SettingsDocument::default()
    );
    assert!(!path.exists(), "load must not create the file");
}

#[test]
fn save_then_load_round_trips_with_private_modes() {
    let root = TempRoot::new("round-trip");
    let folder = root.path().join("nested").join("app");
    let path = folder.join("settings.toml");
    let store = SettingsStore::new(&path);

    store.save(&sample_doc()).expect("save");

    assert_eq!(store.load().expect("load"), sample_doc());
    assert_eq!(mode_of(&path), 0o600, "settings file must be mode 0600");
    assert_eq!(mode_of(&folder), 0o700, "created folder must be mode 0700");
    assert_eq!(mode_of(folder.parent().unwrap()), 0o700);

    let names: Vec<String> = fs::read_dir(&folder)
        .expect("read folder")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(
        names,
        vec!["settings.toml".to_string()],
        "no temp file left behind"
    );
}

#[test]
fn save_replaces_providers_and_keeps_unrelated_tables() {
    let root = TempRoot::new("keep-tables");
    let path = root.path().join("settings.toml");
    fs::write(
        &path,
        "selected = \"old\"\n\n[ui]\ntheme = \"dark\"\n\n[[providers]]\nid = \"old\"\nkind = \"open_ai\"\ndefault_model = \"m\"\n",
    )
    .expect("seed file");
    let store = SettingsStore::new(&path);

    store
        .save(&SettingsDocument {
            selected: None,
            providers: vec![provider("fresh", ProviderKind::DeepSeek, None)],
        })
        .expect("save");

    let text = fs::read_to_string(&path).expect("read back");
    assert!(
        text.contains("[ui]"),
        "unrelated table must be kept: {text}"
    );
    assert!(text.contains("theme = \"dark\""));
    assert!(
        !text.contains("\"old\""),
        "old provider must be replaced: {text}"
    );
    let loaded = store.load().expect("load");
    assert_eq!(loaded.selected, None);
    assert_eq!(loaded.providers.len(), 1);
    assert_eq!(loaded.providers[0].id, "fresh");
}

#[test]
fn broken_file_is_named_in_the_error_and_never_overwritten() {
    let root = TempRoot::new("broken");
    let path = root.path().join("settings.toml");
    let broken = "[[providers]\nid = \"x\"\n";
    fs::write(&path, broken).expect("seed broken file");
    let store = SettingsStore::new(&path);

    let load_err = store.load().expect_err("broken load must fail");
    assert!(matches!(load_err, SettingsError::Invalid { .. }));
    assert!(load_err.to_string().contains("settings.toml"), "{load_err}");
    assert_eq!(
        fs::read_to_string(&path).expect("read"),
        broken,
        "load must not write"
    );

    let save_err = store
        .save(&sample_doc())
        .expect_err("save over broken file must fail");
    assert!(save_err.to_string().contains("settings.toml"), "{save_err}");
    assert_eq!(
        fs::read_to_string(&path).expect("read"),
        broken,
        "save must not overwrite"
    );
}

#[test]
fn symbolic_link_is_refused_for_load_and_save() {
    let root = TempRoot::new("symlink");
    let target = root.path().join("elsewhere.toml");
    let link = root.path().join("settings.toml");
    fs::write(&target, "selected = \"keep\"\n").expect("target");
    symlink(&target, &link).expect("make link");
    let store = SettingsStore::new(&link);

    assert!(matches!(store.load(), Err(SettingsError::Symlink { .. })));
    assert!(matches!(
        store.save(&sample_doc()),
        Err(SettingsError::Symlink { .. })
    ));
    assert_eq!(
        fs::read_to_string(&target).expect("target"),
        "selected = \"keep\"\n"
    );
}

#[test]
fn key_field_in_a_provider_entry_is_refused_and_not_echoed() {
    let root = TempRoot::new("unknown-field");
    let path = root.path().join("settings.toml");
    let secret = "sk-unknown-field-secret-111";
    fs::write(
        &path,
        format!(
            "[[providers]]\nid = \"cloud\"\nkind = \"anthropic\"\ndefault_model = \"m\"\napi_key = \"{secret}\"\n"
        ),
    )
    .expect("seed");
    let store = SettingsStore::new(&path);

    let err = store.load().expect_err("unknown field must be refused");
    let shown = format!("{err} {err:?}");
    assert!(
        shown.contains("api_key"),
        "error should name the field: {shown}"
    );
    assert!(
        !shown.contains(secret),
        "error must not hold the key: {shown}"
    );
}

#[test]
fn secret_named_table_is_refused_on_load_and_save() {
    let root = TempRoot::new("secret-table");
    let path = root.path().join("settings.toml");
    let secret = "sk-top-level-secret-222";
    let seeded = format!("api_key = \"{secret}\"\n");
    fs::write(&path, &seeded).expect("seed");
    let store = SettingsStore::new(&path);

    let load_err = store.load().expect_err("top-level key must be refused");
    assert!(!load_err.to_string().contains(secret));
    assert!(store.save(&sample_doc()).is_err(), "save must refuse too");
    assert_eq!(fs::read_to_string(&path).expect("read"), seeded);

    fs::write(&path, format!("[vendor]\nSecret = \"{secret}\"\n")).expect("nested seed");
    let nested_err = store.load().expect_err("nested key must be refused");
    assert!(!nested_err.to_string().contains(secret));
}

#[test]
fn invalid_provider_ids_are_refused_on_save() {
    let root = TempRoot::new("bad-ids");
    let store = SettingsStore::new(root.path().join("settings.toml"));
    let too_long = "a".repeat(65);
    let bad_ids = ["", "has space", "bad/slash", "dots.here", too_long.as_str()];
    for id in bad_ids {
        let doc = SettingsDocument {
            selected: None,
            providers: vec![provider(id, ProviderKind::OpenAi, None)],
        };
        assert!(store.save(&doc).is_err(), "id {id:?} must be refused");
    }
    assert!(validate_id(&"a".repeat(64)).is_ok());
    assert!(validate_id("Primary_openai-2").is_ok());
    assert!(!root.path().join("settings.toml").exists());
}

#[test]
fn duplicate_ids_and_dangling_selection_are_refused() {
    let root = TempRoot::new("dupes");
    let store = SettingsStore::new(root.path().join("settings.toml"));

    let duplicate = SettingsDocument {
        selected: None,
        providers: vec![
            provider("same", ProviderKind::OpenAi, None),
            provider("same", ProviderKind::Gemini, None),
        ],
    };
    assert!(store.save(&duplicate).is_err());

    let dangling = SettingsDocument {
        selected: Some("missing".to_string()),
        providers: vec![provider("cloud", ProviderKind::Anthropic, None)],
    };
    assert!(store.save(&dangling).is_err());
}

#[test]
fn bad_base_urls_are_refused_on_save_and_load() {
    let root = TempRoot::new("bad-urls");
    let path = root.path().join("settings.toml");
    let store = SettingsStore::new(&path);
    let bad_urls = [
        "http://example.com/v1",
        "ftp://127.0.0.1/v1",
        "https://user:pass@example.com/v1",
        "https://api.example.com/v1?key=sk-query-secret-333",
        "https://api.example.com/v1#frag",
    ];
    for url in bad_urls {
        let doc = SettingsDocument {
            selected: None,
            providers: vec![provider("cloud", ProviderKind::OpenAi, Some(url))],
        };
        let err = store.save(&doc).expect_err("bad URL must be refused");
        assert!(!err.to_string().contains("sk-query-secret-333"), "{err}");
    }
    assert!(!path.exists());

    fs::write(
        &path,
        "[[providers]]\nid = \"cloud\"\nkind = \"open_ai\"\ndefault_model = \"m\"\nbase_url = \"http://example.com/v1\"\n",
    )
    .expect("seed");
    assert!(matches!(store.load(), Err(SettingsError::Invalid { .. })));
}
