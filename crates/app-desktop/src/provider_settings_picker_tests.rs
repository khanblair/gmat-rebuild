//! Window tests for the model list, the model the app picks, and the order of Save and Test.
//! A listener on 127.0.0.1 stands in for every provider.

use std::thread;
use std::time::Duration;

use gpui_kit::{
    Entity, Focusable as _, TestAppContext, VisualTestContext, test::TestWindowExt as _,
};
use ui::components::{ModelList, ProviderKind, ProviderSettings as View, ProviderStatus};

use super::{install_storage, open, save_event_at, status_of, wait_for};

#[path = "provider_settings_server_tests.rs"]
mod server;
use crate::{
    agent_panel_tests::{press_key, settle},
    provider_settings_store::{SaveRequest, run_save},
    provider_settings_store_more_tests::{FAKE_KEY, lock_folder, unlock_folder},
    provider_settings_store_tests::Fixture,
    shell::MainWindow,
};
use server::{GPT_MODELS, PREFIXED, Server, TWO_MODELS};

fn saved(fixture: &Fixture, provider: ProviderKind, key: bool, model: &str, url: &str) {
    let outcome = run_save(
        &fixture.storage,
        SaveRequest {
            provider,
            api_key: key.then(|| FAKE_KEY.to_owned()),
            model: model.to_owned(),
            base_url: Some(url.to_owned()),
        },
    );
    assert_eq!(outcome.result, Ok(()));
}

fn view(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) -> Entity<View> {
    cx.update(|_, cx| shell.read(cx).provider_settings().clone())
}

/// Opens Settings on `provider`, with the saved values loaded.
fn open_on<'a>(
    fixture: &Fixture,
    provider: ProviderKind,
    cx: &'a mut TestAppContext,
) -> (Entity<MainWindow>, &'a mut VisualTestContext) {
    let (shell, cx) = open(cx);
    install_storage(fixture.storage.clone(), cx);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.open_provider_settings(window, cx));
    });
    let has_key = fixture.has_key(provider);
    wait_for(cx, &shell, |shell, cx| {
        let view = shell.provider_settings().read(cx);
        view.state()
            .entry(provider)
            .is_some_and(|entry| entry.has_key == has_key)
    });
    cx.update(|window, cx| {
        let view = shell.read(cx).provider_settings().clone();
        view.update(cx, |view, cx| view.select_provider(provider, window, cx));
    });
    settle(cx);
    (shell, cx)
}

#[derive(Clone, Copy)]
enum Field {
    Key,
    Model,
    Url,
}

fn type_into(field: Field, text: &str, shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    let view = view(shell, cx);
    cx.update(|window, cx| {
        let view = view.read(cx);
        let input = match field {
            Field::Key => view.key_input(),
            Field::Model => view.model_input(),
            Field::Url => view.base_url_input(),
        };
        input.read(cx).focus_handle(cx).focus(window, cx);
    });
    settle(cx);
    press_key(cx, "cmd-a");
    cx.simulate_input(text);
    settle(cx);
}

fn press_button(test: bool, shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    let view = view(shell, cx);
    cx.update(|window, cx| {
        let view = view.read(cx);
        let focus = if test {
            view.test_focus()
        } else {
            view.save_focus()
        };
        focus.clone().focus(window, cx);
    });
    settle(cx);
    press_key(cx, "enter");
}

fn label(id: &'static str, cx: &mut VisualTestContext) -> String {
    cx.update(|window, _| window.find(id).label().unwrap_or_default().to_owned())
}

fn model_field(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) -> String {
    let view = view(shell, cx);
    cx.update(|_, cx| view.read(cx).model_input().read(cx).value().to_string())
}

fn listed(shell: &MainWindow, cx: &gpui_kit::App, provider: ProviderKind) -> bool {
    let view = shell.provider_settings().read(cx);
    matches!(view.model_list(provider), Some(ModelList::Loaded(_)))
}

#[gpui_kit::test]
fn saving_only_a_key_picks_a_model_and_shows_it(cx: &mut TestAppContext) {
    let fixture = Fixture::new("pick-key-only");
    let server = Server::ok(TWO_MODELS);
    let (shell, cx) = open_on(&fixture, ProviderKind::Claude, cx);
    assert_eq!(
        label("provider-key-status", cx),
        "Paste your key, then Save."
    );

    type_into(Field::Url, &server.url, &shell, cx);
    type_into(Field::Key, FAKE_KEY, &shell, cx);
    assert_eq!(label("provider-test", cx), "Save and test Claude");
    press_button(false, &shell, cx);
    wait_for(cx, &shell, |shell, cx| {
        status_of(shell, cx, ProviderKind::Claude) == Some(ProviderStatus::Ready)
            && listed(shell, cx, ProviderKind::Claude)
    });

    assert!(fixture.settings_text().contains("claude-sonnet-9"));
    assert_eq!(model_field(&shell, cx), "claude-sonnet-9");
    assert_eq!(server.methods(), ["GET"], "listed once, nothing tested");
    assert_eq!(
        label("provider-models-line", cx),
        "2 models available. Search to choose, or leave it automatic."
    );
    assert_eq!(
        label("provider-key-status", cx),
        "Press Test to check the connection."
    );
    assert_eq!(label("provider-test", cx), "Test Claude");
}

#[gpui_kit::test]
fn save_and_test_saves_first_then_tests_and_says_it_works(cx: &mut TestAppContext) {
    let fixture = Fixture::new("save-and-test");
    let server = Server::ok(GPT_MODELS);
    let (shell, cx) = open_on(&fixture, ProviderKind::OpenAi, cx);

    type_into(Field::Url, &server.url, &shell, cx);
    type_into(Field::Key, FAKE_KEY, &shell, cx);
    type_into(Field::Model, "gpt-mine", &shell, cx);
    press_button(true, &shell, cx);
    wait_for(cx, &shell, |shell, cx| {
        status_of(shell, cx, ProviderKind::OpenAi) == Some(ProviderStatus::Ready)
            && listed(shell, cx, ProviderKind::OpenAi)
    });

    assert!(fixture.settings_text().contains("gpt-mine"));
    assert_eq!(server.methods().iter().filter(|m| *m == "POST").count(), 1);
    assert_eq!(label("provider-key-status", cx), "Connection works.");
}

#[gpui_kit::test]
fn a_failed_save_tests_nothing_and_an_edit_clears_the_error(cx: &mut TestAppContext) {
    let fixture = Fixture::new("save-fails");
    let server = Server::ok(GPT_MODELS);
    saved(&fixture, ProviderKind::OpenAi, true, "gpt-old", &server.url);
    let (shell, cx) = open_on(&fixture, ProviderKind::OpenAi, cx);

    lock_folder(&fixture);
    type_into(Field::Model, "gpt-new", &shell, cx);
    press_key(cx, "escape");
    type_into(Field::Model, "gpt-new", &shell, cx);
    press_button(true, &shell, cx);
    wait_for(cx, &shell, |shell, cx| {
        matches!(
            status_of(shell, cx, ProviderKind::OpenAi),
            Some(ProviderStatus::Error { .. })
        )
    });
    unlock_folder(&fixture);
    assert!(!server.methods().contains(&"POST".to_owned()));

    type_into(Field::Model, "gpt-newer", &shell, cx);
    cx.update(|window, cx| {
        assert!(window.try_find("provider-error").is_none());
        assert_eq!(
            status_of(shell.read(cx), cx, ProviderKind::OpenAi),
            Some(ProviderStatus::Empty)
        );
    });
}

#[gpui_kit::test]
fn a_test_pressed_before_the_save_ends_does_not_lose_the_save(cx: &mut TestAppContext) {
    let fixture = Fixture::new("save-test-race");
    let server = Server::ok(GPT_MODELS);
    let (shell, cx) = open(cx);
    install_storage(fixture.storage.clone(), cx);

    // Both in one update, so the save has not finished when the test is asked for.
    cx.update(|_, cx| {
        let view = shell.read(cx).provider_settings().clone();
        view.update(cx, |_, cx| {
            cx.emit(save_event_at(
                ProviderKind::OpenAi,
                Some(FAKE_KEY),
                "gpt-raced",
                Some(&server.url),
            ));
            cx.emit(ui::components::ProviderSettingsEvent::Test {
                provider: ProviderKind::OpenAi,
            });
        });
    });
    wait_for(cx, &shell, |shell, cx| {
        let view = shell.provider_settings().read(cx);
        view.state().in_use == Some(ProviderKind::OpenAi)
            && view
                .state()
                .entry(ProviderKind::OpenAi)
                .is_some_and(|entry| entry.model == "gpt-raced" && entry.has_key)
    });
}

#[gpui_kit::test]
fn the_list_opens_searches_and_return_saves_the_model(cx: &mut TestAppContext) {
    let fixture = Fixture::new("pick-search");
    let server = Server::ok(GPT_MODELS);
    saved(&fixture, ProviderKind::OpenAi, true, "gpt-9", &server.url);
    let (shell, cx) = open_on(&fixture, ProviderKind::OpenAi, cx);
    assert!(
        server.methods().is_empty(),
        "opening Settings reads no list"
    );

    cx.update(|window, cx| {
        let view = shell.read(cx).provider_settings().read(cx);
        view.model_input()
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
    });
    settle(cx);
    press_key(cx, "down");
    wait_for(cx, &shell, |shell, cx| {
        listed(shell, cx, ProviderKind::OpenAi)
    });
    assert_eq!(label("model-picker-row-0", cx), "gpt-9");
    assert_eq!(label("model-picker-row-1", cx), "gpt-zeta");

    // Escape closes the list and keeps Settings; the field keeps the saved model.
    press_key(cx, "escape");
    cx.update(|window, cx| {
        assert!(window.try_find("model-picker").is_none());
        assert!(shell.read(cx).provider_settings_open());
    });

    // The search matches the name as well as the id.
    type_into(Field::Model, "Zet", &shell, cx);
    assert_eq!(label("model-picker-row-0", cx), "gpt-zeta");
    assert_eq!(label("model-picker-row-1", cx), "Use \"Zet\"");
    press_key(cx, "down");
    press_key(cx, "up");
    press_key(cx, "enter");
    wait_for(cx, &shell, |shell, cx| {
        let view = shell.provider_settings().read(cx);
        view.state()
            .entry(ProviderKind::OpenAi)
            .is_some_and(|entry| entry.model == "gpt-zeta")
    });
    assert!(fixture.settings_text().contains("gpt-zeta"));
    assert_eq!(model_field(&shell, cx), "gpt-zeta");
    assert_eq!(server.methods(), ["GET"], "the list is kept in memory");

    press_key(cx, "escape");
    cx.update(|_, cx| assert!(!shell.read(cx).provider_settings_open()));
}

/// The field holds the model in use when the list opens. Typing searches for another one.
#[gpui_kit::test]
fn typing_in_the_opened_list_replaces_the_model_in_the_field(cx: &mut TestAppContext) {
    let fixture = Fixture::new("pick-replace");
    let server = Server::ok(GPT_MODELS);
    saved(&fixture, ProviderKind::OpenAi, true, "gpt-9", &server.url);
    let (shell, cx) = open_on(&fixture, ProviderKind::OpenAi, cx);
    cx.update(|window, cx| {
        let view = shell.read(cx).provider_settings().read(cx);
        view.model_input()
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
    });
    settle(cx);
    press_key(cx, "down");
    wait_for(cx, &shell, |shell, cx| {
        listed(shell, cx, ProviderKind::OpenAi)
    });

    cx.simulate_input("zeta");
    settle(cx);
    assert_eq!(model_field(&shell, cx), "zeta");
    assert_eq!(label("model-picker-row-0", cx), "gpt-zeta");
}

#[gpui_kit::test]
fn the_arrow_button_opens_the_list_with_the_field_focused(cx: &mut TestAppContext) {
    let fixture = Fixture::new("pick-arrow");
    let (shell, cx) = open_on(&fixture, ProviderKind::DeepSeek, cx);

    let arrow = cx.update(|window, _| window.find("model-picker-toggle").bounds().center());
    cx.simulate_click(arrow, gpui_kit::Modifiers::default());
    settle(cx);
    cx.simulate_input("abc");
    settle(cx);
    assert_eq!(model_field(&shell, cx), "abc");
    assert_eq!(label("model-picker-row-0", cx), "Use \"abc\"");

    press_key(cx, "escape");
    cx.update(|window, cx| {
        assert!(window.try_find("model-picker").is_none());
        assert!(shell.read(cx).provider_settings_open());
    });
}

#[gpui_kit::test]
fn with_no_key_the_list_says_so_and_a_typed_id_is_not_saved_with_a_typed_key(
    cx: &mut TestAppContext,
) {
    let fixture = Fixture::new("pick-no-key");
    let (shell, cx) = open_on(&fixture, ProviderKind::DeepSeek, cx);

    type_into(Field::Model, "my-own-model", &shell, cx);
    assert_eq!(
        label("model-picker-note", cx),
        "Save a key to see the models."
    );
    let view = view(&shell, cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).model_list(ProviderKind::DeepSeek), None));

    // With an unsaved key on screen, a pick fills the field and saves nothing.
    type_into(Field::Key, FAKE_KEY, &shell, cx);
    type_into(Field::Model, "another-model", &shell, cx);
    press_key(cx, "enter");
    assert_eq!(model_field(&shell, cx), "another-model");
    assert!(!fixture.dir.join("settings.toml").exists());
    assert!(!fixture.has_key(ProviderKind::DeepSeek));
}

#[gpui_kit::test]
fn a_rejected_key_shows_in_the_list_and_retry_reads_it_again(cx: &mut TestAppContext) {
    let fixture = Fixture::new("pick-retry");
    let server = Server::new(
        &[
            (
                "401 Unauthorized",
                r#"{"error":{"message":"Bad key"},"user_id":"u"}"#,
            ),
            ("200 OK", GPT_MODELS),
        ],
        Duration::ZERO,
    );
    saved(&fixture, ProviderKind::OpenAi, true, "gpt-9", &server.url);
    let (shell, cx) = open_on(&fixture, ProviderKind::OpenAi, cx);

    type_into(Field::Model, "gpt", &shell, cx);
    wait_for(cx, &shell, |shell, cx| {
        let view = shell.provider_settings().read(cx);
        matches!(
            view.model_list(ProviderKind::OpenAi),
            Some(ModelList::Failed(_))
        )
    });
    assert_eq!(
        label("model-picker-retry-reason", cx),
        "Models not listed: HTTP 401: the key was rejected (Bad key)"
    );

    let retry = cx.update(|window, _| window.find("model-picker-retry").bounds().center());
    cx.simulate_click(retry, gpui_kit::Modifiers::default());
    wait_for(cx, &shell, |shell, cx| {
        listed(shell, cx, ProviderKind::OpenAi)
    });
    assert_eq!(server.methods(), ["GET", "GET"]);

    // A click on a row saves it too.
    type_into(Field::Model, "zeta", &shell, cx);
    let row = cx.update(|window, _| window.find("model-picker-row-0").bounds().center());
    cx.simulate_click(row, gpui_kit::Modifiers::default());
    wait_for(cx, &shell, |shell, cx| {
        let view = shell.provider_settings().read(cx);
        view.state()
            .entry(ProviderKind::OpenAi)
            .is_some_and(|entry| entry.model == "gpt-zeta")
    });
    assert!(fixture.settings_text().contains("gpt-zeta"));
}

#[gpui_kit::test]
fn a_list_that_cannot_be_read_keeps_the_key_and_offers_retry(cx: &mut TestAppContext) {
    let fixture = Fixture::new("pick-fails");
    let server = Server::new(&[("500 Internal Server Error", "")], Duration::ZERO);
    let (shell, cx) = open_on(&fixture, ProviderKind::Gemini, cx);

    type_into(Field::Url, &server.url, &shell, cx);
    type_into(Field::Key, FAKE_KEY, &shell, cx);
    press_button(true, &shell, cx);
    wait_for(cx, &shell, |shell, cx| {
        status_of(shell, cx, ProviderKind::Gemini)
            == Some(ProviderStatus::Error {
                cause: "Could not pick a model: HTTP 500: Internal Server Error. \
                        Type one or retry."
                    .to_owned(),
            })
    });

    assert!(fixture.has_key(ProviderKind::Gemini));
    assert!(fixture.settings_text().contains("gemini"));
    assert_eq!(server.methods(), ["GET"], "no test without a model");
    // Save is offered again, and tries the list again.
    press_button(false, &shell, cx);
    wait_for(cx, &shell, |_, _| server.methods().len() == 2);
}

#[gpui_kit::test]
fn a_list_read_with_a_removed_key_is_dropped(cx: &mut TestAppContext) {
    let fixture = Fixture::new("pick-stale");
    let server = Server::new(&[("200 OK", GPT_MODELS)], Duration::from_millis(300));
    saved(&fixture, ProviderKind::OpenAi, true, "gpt-9", &server.url);
    let (shell, cx) = open_on(&fixture, ProviderKind::OpenAi, cx);

    type_into(Field::Model, "gpt", &shell, cx);
    let view = view(&shell, cx);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.remove_key_selected(window, cx));
    });
    wait_for(cx, &shell, |shell, cx| {
        let view = shell.provider_settings().read(cx);
        view.state()
            .entry(ProviderKind::OpenAi)
            .is_some_and(|entry| !entry.has_key)
    });
    thread::sleep(Duration::from_millis(600));
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(view.read(cx).model_list(ProviderKind::OpenAi), None);
        assert!(!view.read(cx).model_picker_open());
    });
}

#[gpui_kit::test]
fn return_takes_the_exact_id_that_was_typed_over_an_earlier_partial_match(cx: &mut TestAppContext) {
    let fixture = Fixture::new("pick-exact");
    let server = Server::ok(PREFIXED);
    saved(&fixture, ProviderKind::OpenAi, true, "gpt-old", &server.url);
    let (shell, cx) = open_on(&fixture, ProviderKind::OpenAi, cx);

    type_into(Field::Model, "gpt", &shell, cx);
    wait_for(cx, &shell, |shell, cx| {
        listed(shell, cx, ProviderKind::OpenAi)
    });
    type_into(Field::Model, "gpt-9", &shell, cx);
    press_key(cx, "enter");
    wait_for(cx, &shell, |shell, cx| {
        let view = shell.provider_settings().read(cx);
        view.state()
            .entry(ProviderKind::OpenAi)
            .is_some_and(|entry| entry.model == "gpt-9")
    });
}
