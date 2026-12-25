//! Window tests for the model button: what it shows when the window opens, what a pick in its
//! menu saves, and where the keyboard goes when Settings closes. Temp folder and
//! `MemoryKeyStore` only.

use std::time::{Duration, Instant};

use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, test::TestWindowExt as _};
use ui::components::ProviderKind;

use crate::{
    agent_panel_tests::{open_window, settle},
    provider_settings_store::{SaveRequest, run_save, save_selected_provider},
    provider_settings_store_tests::Fixture,
    shell::MainWindow,
};

const FAKE_KEY: &str = "fake-provider-key-for-model-tests-0001";

/// Saves a provider with a key. The last one saved is the one the agent uses.
fn save_provider(fixture: &Fixture, provider: ProviderKind, model: &str) {
    let request = SaveRequest {
        provider,
        api_key: Some(FAKE_KEY.to_owned()),
        model: model.to_owned(),
        base_url: None,
    };
    assert!(run_save(&fixture.storage, request).result.is_ok());
}

/// Opens the window with the storage already set, as the app does at startup.
fn open_with_saved<'a>(
    fixture: &Fixture,
    cx: &'a mut TestAppContext,
) -> (Entity<MainWindow>, &'a mut VisualTestContext) {
    let storage = fixture.storage.clone();
    cx.update(|cx| cx.set_global(storage));
    open_window(cx, 1280.0, 800.0)
}

fn model_button_label(cx: &mut VisualTestContext) -> String {
    cx.update(|window, _| {
        window
            .find("model-menu-trigger")
            .label()
            .unwrap_or_default()
            .to_owned()
    })
}

/// Waits for the model button to read `expected`. The storage work runs on another thread.
fn wait_for_label(cx: &mut VisualTestContext, expected: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        settle(cx);
        let label = model_button_label(cx);
        if label == expected {
            return;
        }
        assert!(Instant::now() < deadline, "the model button reads {label}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn click(cx: &mut VisualTestContext, id: &'static str) {
    let at = cx.update(|window, _| window.find(id).bounds().center());
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn the_model_button_shows_the_saved_provider_when_the_window_opens(cx: &mut TestAppContext) {
    let fixture = Fixture::new("model-startup");
    save_provider(&fixture, ProviderKind::Claude, "claude-model");

    let (_shell, cx) = open_with_saved(&fixture, cx);

    wait_for_label(cx, "Model: claude-model");
    cx.update(|window, _| {
        assert!(window.try_find("agent-connect-provider").is_none());
    });
}

#[gpui_kit::test]
fn a_pick_in_the_model_menu_is_saved_as_the_provider_the_agent_uses(cx: &mut TestAppContext) {
    let fixture = Fixture::new("model-pick");
    save_provider(&fixture, ProviderKind::Claude, "claude-model");
    save_provider(&fixture, ProviderKind::Gemini, "gemini-model");
    let (_shell, cx) = open_with_saved(&fixture, cx);
    wait_for_label(cx, "Model: gemini-model");

    click(cx, "model-menu-trigger");
    click(cx, "model-menu-option-claude");

    wait_for_label(cx, "Model: claude-model");
    let saved = fixture.storage.settings.load().expect("settings load");
    assert_eq!(
        saved.selected.as_deref(),
        Some(ProviderKind::Claude.id_slug())
    );
}

#[gpui_kit::test]
fn a_provider_with_no_key_is_never_chosen_from_the_menu(cx: &mut TestAppContext) {
    let fixture = Fixture::new("model-no-key");
    save_provider(&fixture, ProviderKind::Claude, "claude-model");
    let (_shell, cx) = open_with_saved(&fixture, cx);
    wait_for_label(cx, "Model: claude-model");

    click(cx, "model-menu-trigger");
    click(cx, "model-menu-option-gemini");

    assert_eq!(model_button_label(cx), "Model: claude-model");
    let saved = fixture.storage.settings.load().expect("settings load");
    assert_eq!(
        saved.selected.as_deref(),
        Some(ProviderKind::Claude.id_slug())
    );
}

#[test]
fn a_provider_that_was_never_saved_cannot_be_chosen() {
    let fixture = Fixture::new("model-unsaved");
    save_provider(&fixture, ProviderKind::Claude, "claude-model");

    let result = save_selected_provider(&fixture.storage, ProviderKind::Gemini);

    assert!(result.is_err());
    let saved = fixture.storage.settings.load().expect("settings load");
    assert_eq!(
        saved.selected.as_deref(),
        Some(ProviderKind::Claude.id_slug())
    );
}

#[gpui_kit::test]
fn closing_settings_with_the_agent_panel_closed_focuses_the_work_area(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.toggle_agent_panel(window, cx);
            assert!(!this.agent_panel_open());
            this.open_provider_settings(window, cx);
        });
    });
    settle(cx);

    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.close_provider_settings(window, cx));
    });
    settle(cx);

    cx.update(|window, cx| {
        assert!(shell.read(cx).work_focus().is_focused(window));
    });
}
