//! Headless window tests for `ProviderSettings` states, keyboard flows, masking, and wrapping.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    Entity, Focusable as _, Modifiers, Role, TestAppContext, VisualTestContext, px,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use ui::components::{
    ProviderEntry, ProviderKind, ProviderSettingsEvent, ProviderSettingsState, ProviderStatus,
};

use crate::{
    agent_panel_tests::{open_window, press_key, settle},
    shell::MainWindow,
};

const FAKE_TEST_KEY: &str = "fake-api-key-for-ui-test-only-0001";

fn subscribe_settings_events(
    shell: &Entity<MainWindow>,
    cx: &mut VisualTestContext,
) -> (
    Rc<RefCell<Vec<ProviderSettingsEvent>>>,
    gpui_kit::Subscription,
) {
    let events = Rc::new(RefCell::new(Vec::new()));
    let captured = events.clone();
    let sub = cx.update(|_, cx| {
        let settings = shell.read(cx).provider_settings().clone();
        cx.subscribe(&settings, move |_, event: &ProviderSettingsEvent, _| {
            captured.borrow_mut().push(event.clone());
        })
    });
    (events, sub)
}

fn set_settings_state(
    shell: &Entity<MainWindow>,
    state: ProviderSettingsState,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| {
            this.set_provider_settings_state(state, window, cx);
        });
    });
    settle(cx);
}

/// Opens Settings from the model menu: click the trigger, then "Provider settings" at the foot.
fn open_from_model_menu(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    let trigger = cx.update(|window, _| window.find("model-menu-trigger").bounds().center());
    cx.simulate_click(trigger, Modifiers::default());
    settle(cx);
    let settings_row = cx.update(|window, _| window.find("model-menu-settings").bounds().center());
    cx.simulate_click(settings_row, Modifiers::default());
    settle(cx);
    cx.update(|window, cx| {
        assert!(shell.read(cx).provider_settings_open());
        assert!(window.try_find("provider-settings").is_some());
    });
}

fn state_with_selected(
    provider: ProviderKind,
    has_key: bool,
    status: ProviderStatus,
) -> ProviderSettingsState {
    let entries = ProviderKind::ALL
        .iter()
        .copied()
        .map(|p| {
            if p == provider {
                ProviderEntry {
                    provider: p,
                    has_key,
                    model: "test-model-1".to_owned(),
                    base_url: None,
                    status: status.clone(),
                }
            } else {
                ProviderEntry::empty(p)
            }
        })
        .collect();
    ProviderSettingsState {
        selected: provider,
        in_use: Some(provider),
        entries,
    }
}

#[gpui_kit::test]
fn opens_from_agent_header_and_shows_all_providers_and_states_as_text(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    open_from_model_menu(&shell, cx);

    cx.update(|window, _| {
        for provider in ProviderKind::ALL {
            let row = window.find(format!("provider-row-{}", provider.id_slug()));
            let label = row.label().expect("provider row label");
            assert!(label.contains(provider.label()), "row label was: {label}");
        }
        assert!(window.try_find("provider-privacy-notice").is_some());
    });

    let cases = [
        (ProviderStatus::Empty, false, "Empty"),
        (ProviderStatus::Testing, true, "Testing"),
        (ProviderStatus::Ready, true, "Ready"),
        (
            ProviderStatus::Error {
                cause: "Invalid API key returned HTTP 401".to_owned(),
            },
            true,
            "Error",
        ),
    ];

    for (status, has_key, expected_word) in cases {
        set_settings_state(
            &shell,
            state_with_selected(ProviderKind::OpenRouter, has_key, status.clone()),
            cx,
        );
        cx.update(|window, _| {
            let badge = window.find("provider-status-badge");
            assert_eq!(badge.label(), Some(expected_word));
            let row_badge = window.find("provider-row-status-openrouter");
            assert_eq!(row_badge.label(), Some(expected_word));

            if let ProviderStatus::Error { cause } = &status {
                let err = window.find("provider-error");
                let text = err.label().expect("error label");
                assert!(text.contains("OpenRouter"), "error missed provider: {text}");
                assert!(text.contains(cause), "error missed cause: {text}");
            } else {
                assert!(window.try_find("provider-error").is_none());
            }
        });
    }
}

fn assert_key_cleared_and_absent(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let key_value = shell
            .read(cx)
            .provider_settings()
            .read(cx)
            .key_input()
            .read(cx)
            .value()
            .to_string();
        assert_eq!(key_value, "");

        let key_el = window.find_by_label("Claude API key");
        assert!(!key_el.label().unwrap_or_default().contains(FAKE_TEST_KEY));
        assert!(!key_el.value().unwrap_or_default().contains(FAKE_TEST_KEY));
        let status_el = window.find("provider-key-status");
        assert!(
            !status_el
                .label()
                .unwrap_or_default()
                .contains(FAKE_TEST_KEY)
        );
    });
}

fn focus_and_press_enter(
    get_focus: impl FnOnce(&MainWindow, &gpui_kit::App) -> gpui_kit::FocusHandle,
    shell: &Entity<MainWindow>,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, cx| {
        let focus = get_focus(shell.read(cx), cx);
        focus.focus(window, cx);
    });
    settle(cx);
    press_key(cx, "enter");
}

fn type_key_and_model(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        assert_eq!(
            window.find_by_label("Claude API key").role(),
            Some(Role::PasswordInput)
        );
        let key_input = shell
            .read(cx)
            .provider_settings()
            .read(cx)
            .key_input()
            .clone();
        assert!(key_input.read(cx).presentation().is_masked());
        key_input.read(cx).focus_handle(cx).focus(window, cx);
    });
    settle(cx);
    cx.simulate_input(FAKE_TEST_KEY);
    settle(cx);
    cx.update(|window, _| {
        let key_el = window.find_by_label("Claude API key");
        assert!(
            !key_el.value().unwrap_or_default().contains(FAKE_TEST_KEY),
            "masked key input exposed raw value in accessibility tree"
        );
    });

    cx.update(|window, cx| {
        let model_input = shell
            .read(cx)
            .provider_settings()
            .read(cx)
            .model_input()
            .clone();
        model_input.read(cx).focus_handle(cx).focus(window, cx);
    });
    settle(cx);
    cx.simulate_input("claude-sonnet-4");
    settle(cx);
}

#[gpui_kit::test]
fn key_is_masked_cleared_on_save_and_redacted_in_event_debug(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let (events, _sub) = subscribe_settings_events(&shell, cx);
    open_from_model_menu(&shell, cx);
    type_key_and_model(&shell, cx);

    focus_and_press_enter(
        |view, cx| view.provider_settings().read(cx).save_focus().clone(),
        &shell,
        cx,
    );

    assert_eq!(events.borrow().len(), 1);
    let debug_text = format!("{:?}", events.borrow()[0]);
    assert!(!debug_text.contains(FAKE_TEST_KEY));
    assert!(debug_text.contains("REDACTED"));
    match &events.borrow()[0] {
        ProviderSettingsEvent::Save {
            provider,
            api_key,
            model,
            base_url,
        } => {
            assert_eq!(*provider, ProviderKind::Claude);
            assert_eq!(api_key.as_ref().map(|k| k.expose()), Some(FAKE_TEST_KEY));
            assert_eq!(model, "claude-sonnet-4");
            assert_eq!(*base_url, None);
        }
        other => panic!("unexpected event: {other:?}"),
    }
    assert_key_cleared_and_absent(&shell, cx);
}

#[gpui_kit::test]
fn save_test_and_remove_work_by_keyboard_and_arrow_keys_switch_providers(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    let (events, _sub) = subscribe_settings_events(&shell, cx);

    // The model menu's trigger opens the menu; "End" moves to its "Provider settings" row.
    focus_and_press_enter(
        |view, cx| {
            view.agent_panel()
                .read(cx)
                .model_menu()
                .read(cx)
                .trigger_focus()
                .clone()
        },
        &shell,
        cx,
    );
    press_key(cx, "end");
    press_key(cx, "enter");
    cx.update(|_, cx| {
        assert!(shell.read(cx).provider_settings_open());
        assert_eq!(
            shell.read(cx).provider_settings().read(cx).selected(),
            ProviderKind::Claude
        );
    });

    press_key(cx, "down");
    cx.update(|_, cx| {
        assert_eq!(
            shell.read(cx).provider_settings().read(cx).selected(),
            ProviderKind::OpenAi
        );
    });

    set_settings_state(
        &shell,
        state_with_selected(ProviderKind::OpenAi, true, ProviderStatus::Ready),
        cx,
    );
    focus_and_press_enter(
        |view, cx| view.provider_settings().read(cx).test_focus().clone(),
        &shell,
        cx,
    );
    focus_and_press_enter(
        |view, cx| view.provider_settings().read(cx).remove_focus().clone(),
        &shell,
        cx,
    );

    assert_eq!(
        *events.borrow(),
        vec![
            ProviderSettingsEvent::Test {
                provider: ProviderKind::OpenAi,
            },
            ProviderSettingsEvent::RemoveKey {
                provider: ProviderKind::OpenAi,
            },
        ]
    );
}

#[gpui_kit::test]
fn escape_closes_settings_before_compact_agent_overlay_and_restores_focus(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 960.0, 640.0);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.toggle_agent_panel(window, cx));
    });
    settle(cx);

    open_from_model_menu(&shell, cx);
    cx.update(|_, cx| {
        let view = shell.read(cx);
        assert!(view.agent_panel_open());
        assert!(view.provider_settings_open());
    });

    // First Escape closes ProviderSettings only.
    press_key(cx, "escape");
    cx.update(|window, cx| {
        let view = shell.read(cx);
        assert!(!view.provider_settings_open());
        assert!(view.agent_panel_open());
        assert!(
            view.agent_panel()
                .read(cx)
                .input_state()
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
        );
    });

    // Second Escape closes the compact agent overlay.
    press_key(cx, "escape");
    cx.update(|_, cx| {
        assert!(!shell.read(cx).agent_panel_open());
    });
}

#[gpui_kit::test]
fn long_error_text_wraps_inside_dialog_at_minimum_window_width(cx: &mut TestAppContext) {
    let (shell, cx) = open_window(cx, 960.0, 640.0);
    cx.update(|window, cx| {
        shell.update(cx, |this, cx| this.toggle_agent_panel(window, cx));
    });
    settle(cx);
    open_from_model_menu(&shell, cx);

    let long_cause = format!("upstream_timeout_{}", "X".repeat(200));
    set_settings_state(
        &shell,
        state_with_selected(
            ProviderKind::DeepSeek,
            true,
            ProviderStatus::Error {
                cause: long_cause.clone(),
            },
        ),
        cx,
    );

    cx.update(|window, _| {
        let dialog = window.find("provider-settings").bounds();
        assert!(dialog.right() <= px(960.0), "dialog overflowed right edge");
        assert!(
            dialog.bottom() <= px(640.0),
            "dialog overflowed bottom edge"
        );

        let error_el = window.find("provider-error");
        let error_bounds = error_el.bounds();
        assert!(
            error_bounds.right() <= dialog.right(),
            "error banner overflowed dialog: {error_bounds:?} vs {dialog:?}"
        );
        assert!(
            error_bounds.size.height >= px(64.0),
            "long error text did not wrap: {error_bounds:?}"
        );
        let label = error_el.label().expect("error label");
        assert!(label.contains("DeepSeek"));
        assert!(label.contains(&long_cause));

        // The close button sits in the screen's header, outside the providers view.
        let screen = window.find("provider-settings-dialog-frame").bounds();
        let close = window.find("provider-settings-close").bounds();
        assert!(
            close.right() <= screen.right() && close.bottom() <= screen.bottom(),
            "close button clipped: {close:?} vs {screen:?}"
        );

        for id in ["provider-save", "provider-test", "provider-remove"] {
            let bounds = window.find(id).bounds();
            assert!(
                bounds.right() <= dialog.right(),
                "{id} clipped horizontally: {bounds:?} vs {dialog:?}"
            );
            assert!(
                bounds.bottom() <= dialog.bottom(),
                "{id} clipped vertically: {bounds:?} vs {dialog:?}"
            );
        }
    });
}

#[gpui_kit::test]
fn custom_base_url_shows_host_warning_and_the_screen_blocks_clicks_underneath(
    cx: &mut TestAppContext,
) {
    let (shell, cx) = open_window(cx, 1280.0, 800.0);
    open_from_model_menu(&shell, cx);

    cx.update(|window, cx| {
        let url_input = shell
            .read(cx)
            .provider_settings()
            .read(cx)
            .base_url_input()
            .clone();
        url_input.read(cx).focus_handle(cx).focus(window, cx);
    });
    settle(cx);
    cx.simulate_input("https://gateway.example.org/v1");
    settle(cx);

    cx.update(|window, _| {
        let warn = window.find("provider-base-url-warning");
        let text = warn.label().expect("warning text");
        assert!(text.contains("gateway.example.org"));
    });

    // The Plot tab exists once a plot is shown. Show it, then focus the script again, so the Plot
    // tab sits under the scrim without being the active tab.
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.set_active_tab(crate::panels::work_area::WorkTab::Plot, cx);
            this.set_active_tab(crate::panels::work_area::WorkTab::Script, cx);
        })
    });
    settle(cx);

    // The screen covers the window: a click over the Plot tab underneath does not reach it.
    let plot_tab = cx.update(|window, _| window.find_by_label("Plot").bounds().center());
    cx.simulate_click(plot_tab, Modifiers::default());
    settle(cx);
    cx.update(|_, cx| {
        assert!(shell.read(cx).provider_settings_open());
        assert_eq!(
            shell.read(cx).active_tab(),
            crate::panels::work_area::WorkTab::Script
        );
    });
}
