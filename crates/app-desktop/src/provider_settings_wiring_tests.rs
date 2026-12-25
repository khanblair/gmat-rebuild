//! Window tests for the provider settings wiring: screen events reach the settings file, and
//! results reach the screen. Each test uses a temp folder and a `MemoryKeyStore`, or a key
//! store that refuses writes. Connection tests use a listener on 127.0.0.1 only.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{App, Entity, TestAppContext, VisualTestContext};
use providers::KeyStore;
use ui::components::{ProviderKind, ProviderSettingsEvent, ProviderStatus, SecretKey};

use crate::{
    agent_panel_tests::{open_window, settle},
    provider_settings_store::ProviderStorage,
    provider_settings_store_more_tests::{
        FAKE_KEY as MORE_KEY, RefusingSet, STREAM_OK, capture_listener, lock_folder,
        stall_listener, unlock_folder,
    },
    provider_settings_store_tests::Fixture,
    shell::MainWindow,
};

#[path = "provider_settings_picker_tests.rs"]
mod picker;

const FAKE_KEY: &str = "fake-provider-key-for-wiring-tests-0001";

/// Opens the window. Test results come back from other threads, so the test scheduler must
/// be allowed to park while it waits for them.
fn open(cx: &mut TestAppContext) -> (Entity<MainWindow>, &mut VisualTestContext) {
    cx.executor().allow_parking();
    open_window(cx, 1280.0, 800.0)
}

fn install_storage(storage: ProviderStorage, cx: &mut VisualTestContext) {
    cx.update(|_, cx| cx.set_global(storage));
}

fn emit(shell: &Entity<MainWindow>, event: ProviderSettingsEvent, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let view = shell.read(cx).provider_settings().clone();
        view.update(cx, |_, cx| cx.emit(event));
    });
    settle(cx);
}

/// Puts the saved values into the input fields, as the screen does after a load. A test is
/// refused while the fields differ from what is saved.
fn sync_fields(shell: &Entity<MainWindow>, provider: ProviderKind, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            let mut state = this.provider_settings().read(cx).state().clone();
            state.selected = provider;
            this.set_provider_settings_state(state, window, cx);
        });
    });
    settle(cx);
}

/// Saving a key reads the model list, so the base URL is a closed loopback port: no test
/// may reach a real provider.
fn save_event(provider: ProviderKind, key: Option<&str>, model: &str) -> ProviderSettingsEvent {
    save_event_at(provider, key, model, Some("http://127.0.0.1:9/v1"))
}

fn save_event_at(
    provider: ProviderKind,
    key: Option<&str>,
    model: &str,
    base_url: Option<&str>,
) -> ProviderSettingsEvent {
    ProviderSettingsEvent::Save {
        provider,
        api_key: key.map(SecretKey::new),
        model: model.to_owned(),
        base_url: base_url.map(str::to_owned),
    }
}

fn status_of(shell: &MainWindow, cx: &App, provider: ProviderKind) -> Option<ProviderStatus> {
    shell
        .provider_settings()
        .read(cx)
        .state()
        .entry(provider)
        .map(|entry| entry.status.clone())
}

/// Pumps the window until `done` holds. Background work reports back through the window.
fn wait_for(
    cx: &mut VisualTestContext,
    shell: &Entity<MainWindow>,
    mut done: impl FnMut(&MainWindow, &App) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        settle(cx);
        if cx.update(|_, cx| done(shell.read(cx), cx)) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the screen"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[gpui_kit::test]
fn save_reaches_the_settings_file_and_the_screen(cx: &mut TestAppContext) {
    let fixture = Fixture::new("wire-save");
    let (shell, cx) = open(cx);
    install_storage(fixture.storage.clone(), cx);

    emit(
        &shell,
        save_event(ProviderKind::Claude, Some(FAKE_KEY), "claude-wired-1"),
        cx,
    );
    wait_for(cx, &shell, |shell, cx| {
        status_of(shell, cx, ProviderKind::Claude) == Some(ProviderStatus::Ready)
    });

    assert!(fixture.has_key(ProviderKind::Claude));
    assert!(fixture.settings_text().contains("claude-wired-1"));
    assert!(!fixture.settings_text().contains(FAKE_KEY));
    cx.update(|_, cx| {
        let view = shell.read(cx).provider_settings().read(cx);
        let entry = view.state().entry(ProviderKind::Claude).expect("claude");
        assert!(entry.has_key);
        assert_eq!(entry.model, "claude-wired-1");
    });
}

#[gpui_kit::test]
fn two_quick_saves_leave_the_newer_values_on_disk_and_on_screen(cx: &mut TestAppContext) {
    let fixture = Fixture::new("wire-quick");
    let (shell, cx) = open(cx);
    install_storage(fixture.storage.clone(), cx);

    emit(
        &shell,
        save_event(ProviderKind::OpenAi, Some(FAKE_KEY), "gpt-first"),
        cx,
    );
    emit(
        &shell,
        save_event(ProviderKind::OpenAi, None, "gpt-second"),
        cx,
    );
    wait_for(cx, &shell, |shell, cx| {
        let view = shell.provider_settings().read(cx);
        view.state()
            .entry(ProviderKind::OpenAi)
            .is_some_and(|entry| entry.model == "gpt-second" && entry.has_key)
    });

    assert!(fixture.settings_text().contains("gpt-second"));
    assert!(!fixture.settings_text().contains("gpt-first"));
    assert!(fixture.has_key(ProviderKind::OpenAi));
}

#[gpui_kit::test]
fn save_without_storage_shows_the_problem_on_the_provider(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);

    emit(
        &shell,
        save_event(ProviderKind::Gemini, Some(FAKE_KEY), "gemini-x"),
        cx,
    );
    wait_for(cx, &shell, |shell, cx| {
        matches!(
            status_of(shell, cx, ProviderKind::Gemini),
            Some(ProviderStatus::Error { ref cause }) if cause.contains("not set up")
        )
    });
}

#[gpui_kit::test]
fn opening_the_screen_shows_the_saved_settings_and_no_key_text(cx: &mut TestAppContext) {
    let fixture = Fixture::new("wire-open");
    let saved = crate::provider_settings_store::run_save(
        &fixture.storage,
        crate::provider_settings_store::SaveRequest {
            provider: ProviderKind::OpenAi,
            api_key: Some(FAKE_KEY.to_owned()),
            model: "gpt-open-1".to_owned(),
            base_url: None,
        },
    );
    assert_eq!(saved.result, Ok(()));
    let (shell, cx) = open(cx);
    install_storage(fixture.storage.clone(), cx);

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.open_provider_settings(window, cx));
    });
    wait_for(cx, &shell, |shell, cx| {
        let view = shell.provider_settings().read(cx);
        view.selected() == ProviderKind::OpenAi
            && view
                .state()
                .entry(ProviderKind::OpenAi)
                .is_some_and(|entry| entry.model == "gpt-open-1" && entry.has_key)
    });
    cx.update(|_, cx| {
        let view = shell.read(cx).provider_settings().read(cx);
        assert_eq!(view.key_input().read(cx).value().to_string(), "");
    });
}

#[gpui_kit::test]
fn a_successful_test_through_the_window_turns_the_provider_ready(cx: &mut TestAppContext) {
    let fixture = Fixture::new("wire-test-ok");
    let (url, request_text) = capture_listener(STREAM_OK);
    let (shell, cx) = open(cx);
    install_storage(fixture.storage.clone(), cx);

    emit(
        &shell,
        save_event_at(
            ProviderKind::OpenAi,
            Some(MORE_KEY),
            "gpt-test-1",
            Some(&url),
        ),
        cx,
    );
    wait_for(cx, &shell, |shell, cx| {
        status_of(shell, cx, ProviderKind::OpenAi) == Some(ProviderStatus::Ready)
    });
    sync_fields(&shell, ProviderKind::OpenAi, cx);

    emit(
        &shell,
        ProviderSettingsEvent::Test {
            provider: ProviderKind::OpenAi,
        },
        cx,
    );
    wait_for(cx, &shell, |shell, cx| {
        status_of(shell, cx, ProviderKind::OpenAi) == Some(ProviderStatus::Ready)
    });

    let sent = request_text
        .recv_timeout(Duration::from_secs(5))
        .expect("listener saw the test request");
    assert!(
        sent.contains(MORE_KEY),
        "stored key was not sent to 127.0.0.1"
    );
}

#[gpui_kit::test]
fn remove_key_through_the_window_clears_the_key_and_keeps_the_model(cx: &mut TestAppContext) {
    let fixture = Fixture::new("wire-remove");
    let (shell, cx) = open(cx);
    install_storage(fixture.storage.clone(), cx);

    emit(
        &shell,
        save_event(ProviderKind::DeepSeek, Some(FAKE_KEY), "deepseek-wired"),
        cx,
    );
    wait_for(cx, &shell, |shell, cx| {
        status_of(shell, cx, ProviderKind::DeepSeek) == Some(ProviderStatus::Ready)
    });

    emit(
        &shell,
        ProviderSettingsEvent::RemoveKey {
            provider: ProviderKind::DeepSeek,
        },
        cx,
    );
    wait_for(cx, &shell, |shell, cx| {
        shell
            .provider_settings()
            .read(cx)
            .state()
            .entry(ProviderKind::DeepSeek)
            .is_some_and(|entry| !entry.has_key && entry.status == ProviderStatus::Empty)
    });

    assert!(!fixture.has_key(ProviderKind::DeepSeek));
    assert!(fixture.settings_text().contains("deepseek-wired"));
}

#[gpui_kit::test]
fn a_late_test_result_does_not_replace_a_newer_save(cx: &mut TestAppContext) {
    let fixture = Fixture::new("wire-late");
    let url = stall_listener();
    let mut storage = fixture.storage.clone();
    storage.test_time_limit = Duration::from_millis(300);
    let (shell, cx) = open(cx);
    install_storage(storage, cx);

    emit(
        &shell,
        save_event_at(ProviderKind::OpenAi, Some(MORE_KEY), "gpt-late", Some(&url)),
        cx,
    );
    wait_for(cx, &shell, |shell, cx| {
        status_of(shell, cx, ProviderKind::OpenAi) == Some(ProviderStatus::Ready)
    });
    sync_fields(&shell, ProviderKind::OpenAi, cx);

    emit(
        &shell,
        ProviderSettingsEvent::Test {
            provider: ProviderKind::OpenAi,
        },
        cx,
    );
    emit(
        &shell,
        save_event_at(ProviderKind::OpenAi, None, "gpt-late", Some(&url)),
        cx,
    );
    // Long enough for the test's own time limit to pass.
    std::thread::sleep(Duration::from_millis(900));
    wait_for(cx, &shell, |shell, cx| {
        status_of(shell, cx, ProviderKind::OpenAi) == Some(ProviderStatus::Ready)
    });
    cx.update(|_, cx| {
        assert_eq!(
            status_of(shell.read(cx), cx, ProviderKind::OpenAi),
            Some(ProviderStatus::Ready)
        );
    });
}

#[gpui_kit::test]
fn a_settings_write_failure_after_the_key_is_stored_shows_an_error_and_keeps_the_model(
    cx: &mut TestAppContext,
) {
    let fixture = Fixture::new("wire-write-fail");
    let first = crate::provider_settings_store::run_save(
        &fixture.storage,
        crate::provider_settings_store::SaveRequest {
            provider: ProviderKind::Claude,
            api_key: None,
            model: "claude-old".to_owned(),
            base_url: None,
        },
    );
    assert_eq!(first.result, Ok(()));
    let (shell, cx) = open(cx);
    install_storage(fixture.storage.clone(), cx);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.open_provider_settings(window, cx));
    });
    wait_for(cx, &shell, |shell, cx| {
        shell
            .provider_settings()
            .read(cx)
            .state()
            .entry(ProviderKind::Claude)
            .is_some_and(|entry| entry.model == "claude-old")
    });

    lock_folder(&fixture);
    emit(
        &shell,
        save_event(ProviderKind::Claude, Some(FAKE_KEY), "claude-new"),
        cx,
    );
    wait_for(cx, &shell, |shell, cx| {
        matches!(
            status_of(shell, cx, ProviderKind::Claude),
            Some(ProviderStatus::Error { .. })
        )
    });
    unlock_folder(&fixture);

    cx.update(|_, cx| {
        let view = shell.read(cx).provider_settings().read(cx);
        let entry = view.state().entry(ProviderKind::Claude).expect("claude");
        assert_eq!(entry.model, "claude-old");
        assert!(entry.has_key, "the key was stored before the write failed");
    });
    assert!(!fixture.settings_text().contains("claude-new"));
}

#[gpui_kit::test]
fn a_key_store_that_refuses_writes_shows_the_cause_on_the_provider(cx: &mut TestAppContext) {
    let fixture = Fixture::new("wire-set-fail");
    let storage = ProviderStorage {
        settings: fixture.storage.settings.clone(),
        keys: Arc::new(RefusingSet(fixture.memory.clone())) as Arc<dyn KeyStore>,
        test_time_limit: Duration::from_secs(20),
    };
    let (shell, cx) = open(cx);
    install_storage(storage, cx);

    emit(
        &shell,
        save_event(ProviderKind::Gemini, Some(FAKE_KEY), "gemini-refused"),
        cx,
    );
    wait_for(cx, &shell, |shell, cx| {
        matches!(
            status_of(shell, cx, ProviderKind::Gemini),
            Some(ProviderStatus::Error { ref cause }) if cause.contains("refused by test")
        )
    });
    assert!(!fixture.dir.join("settings.toml").exists());
}
