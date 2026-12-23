//! The seven pages of the Settings screen, in sidebar order. Each page is a toolkit `SettingPage`
//! built from the window state at render time. A control that changes a setting calls back into
//! the main window, which applies and saves the change. The GMAT engine, data and about pages
//! only show values.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::{
    Action, AnyElement, App, Context, IntoElement, Keystroke, ParentElement, SharedString, Styled,
    Window,
    component::{
        ActiveTheme as _, Sizable as _, Theme,
        button::Button,
        h_flex,
        kbd::Kbd,
        setting::{SettingField, SettingGroup, SettingItem, SettingPage},
    },
    div, px,
};
use ui::components::{AgentPanelEvent, ChangeRule, render_settings_permissions};
use ui::tokens::{SPACE_2, SPACE_3, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE};

use crate::actions::{
    CloseTab, NewMission, OpenHelp, OpenMission, OpenSettings, RunMission, SaveScript, StopRun,
    ToggleAgentPanel, ToggleLeftPanel, ToggleMessagesPanel,
};
use crate::panels::settings_overlay::{EngineView, SettingsSection};
use crate::run_config::default_settings_path;
use crate::shell::MainWindow;
use crate::ui_settings::{ScriptNameDisplay, ThemeChoice};

/// Space above the providers box that the title row and the page margins take.
const PROVIDER_CHROME_HEIGHT: f32 = 120.0;
/// The least height of the providers box, so its controls stay usable in a small window.
const PROVIDER_MIN_HEIGHT: f32 = 320.0;

/// Every page of the Settings screen, in the order of `SettingsSection::ALL`.
pub(crate) fn settings_pages(
    view: &MainWindow,
    window: &Window,
    cx: &mut Context<MainWindow>,
) -> Vec<SettingPage> {
    vec![
        appearance_page(view, cx),
        providers_page(view, window),
        permissions_page(view),
        engine_page(view, cx),
        shortcuts_page(window),
        data_page(),
        about_page(),
    ]
}

/// Theme and the field script name display. A dropdown applies its choice at once.
fn appearance_page(view: &MainWindow, cx: &mut Context<MainWindow>) -> SettingPage {
    let weak = cx.entity().downgrade();

    let theme_options: Vec<(SharedString, SharedString)> = ThemeChoice::ALL
        .iter()
        .map(|choice| {
            (
                SharedString::from(choice.key()),
                SharedString::from(choice.label()),
            )
        })
        .collect();
    let theme_now = SharedString::from(view.resource_book.theme.key());
    let theme_weak = weak.clone();
    let theme_field = SettingField::dropdown(
        theme_options,
        move |_: &App| theme_now.clone(),
        move |value: SharedString, cx: &mut App| {
            if let Some(choice) = ThemeChoice::from_key(&value) {
                let _ = theme_weak.update(cx, |this, cx| this.set_theme_choice(choice, cx));
            }
        },
    );

    let script_options: Vec<(SharedString, SharedString)> = vec![
        (
            SharedString::from(ScriptNameDisplay::Always.key()),
            SharedString::from("Always"),
        ),
        (
            SharedString::from(ScriptNameDisplay::OnHover.key()),
            SharedString::from("On hover"),
        ),
    ];
    let script_now = SharedString::from(view.resource_book.script_names.key());
    let script_field = SettingField::dropdown(
        script_options,
        move |_: &App| script_now.clone(),
        move |value: SharedString, cx: &mut App| {
            if let Some(choice) = ScriptNameDisplay::from_key(&value) {
                let _ = weak.update(cx, |this, cx| this.set_script_name_display(choice, cx));
            }
        },
    );

    SettingPage::new(SettingsSection::Appearance.label())
        .resettable(false)
        .group(
            SettingGroup::new()
                .title("Theme")
                .description("System follows macOS. Light and Dark stay until you change them.")
                .item(SettingItem::new("Theme", theme_field).id("settings-theme")),
        )
        .group(
            SettingGroup::new().title("Resource fields").item(
                SettingItem::new("GMAT script names", script_field).id("settings-script-names"),
            ),
        )
}

/// The existing providers view, in a box with a fixed height so it scrolls inside the page.
fn providers_page(view: &MainWindow, window: &Window) -> SettingPage {
    let provider = view.provider_settings().clone();
    let height = provider_box_height(window);
    SettingPage::new(SettingsSection::Providers.label())
        .resettable(false)
        .group(
            SettingGroup::new().item(SettingItem::render(move |_, _, _| {
                div()
                    .w_full()
                    .h(px(height))
                    .min_h_0()
                    .child(provider.clone())
            })),
        )
}

/// The height of the providers box: the window less the title row and the page margins.
fn provider_box_height(window: &Window) -> f32 {
    (f32::from(window.viewport_size().height) - PROVIDER_CHROME_HEIGHT).max(PROVIDER_MIN_HEIGHT)
}

/// The saved rule for each action. A change goes to the agent panel, which saves it as its own
/// "Saved rules" list does.
fn permissions_page(view: &MainWindow) -> SettingPage {
    let rules = view.agent.permissions.rows.rules.clone();
    let problem = view.agent.permissions.rows.problem.clone();
    let panel = view.agent_panel().clone();
    let on_change: ChangeRule = Rc::new(move |action, rule, _, cx| {
        panel.update(cx, |_, cx| {
            cx.emit(AgentPanelEvent::RuleChanged { action, rule })
        });
    });
    SettingPage::new(SettingsSection::Permissions.label())
        .resettable(false)
        .group(
            SettingGroup::new().item(SettingItem::render(move |_, _, cx| {
                render_settings_permissions(
                    &rules,
                    problem.as_deref(),
                    on_change.clone(),
                    cx.theme(),
                )
            })),
        )
}

/// The GMAT engine. It shows the check result, the paths in use and the GMAT install, and a button
/// that chooses the install folder.
fn engine_page(view: &MainWindow, cx: &mut Context<MainWindow>) -> SettingPage {
    let engine: &EngineView = &view.settings.engine;
    let status = match &engine.status {
        None => "Checking...".to_owned(),
        Some(Ok(())) => "Found".to_owned(),
        Some(Err(reason)) => reason.clone(),
    };
    let host = engine.host.clone().unwrap_or_else(|| "Not set".to_owned());
    let folder = engine
        .engine
        .clone()
        .unwrap_or_else(|| "Not set".to_owned());
    let install = engine.install.clone();
    let shell = cx.entity().downgrade();
    SettingPage::new(SettingsSection::GmatEngine.label())
        .resettable(false)
        .group(
            SettingGroup::new()
                .title("Engine")
                .description(
                    "The app uses its bundled engine, or the paths in GMAT_HOST and GMAT_ENGINE.",
                )
                .item(SettingItem::render(move |_, _, cx| {
                    info_row("Status", status.clone(), cx.theme())
                }))
                .item(SettingItem::render(move |_, _, cx| {
                    info_row("Engine host", host.clone(), cx.theme())
                }))
                .item(SettingItem::render(move |_, _, cx| {
                    info_row("GMAT folder", folder.clone(), cx.theme())
                }))
                .item(SettingItem::render(move |_, _, cx| {
                    info_row("GMAT install", install.clone(), cx.theme())
                }))
                .item(SettingItem::render(move |_, _, _| {
                    let shell = shell.clone();
                    Button::new("settings-choose-gmat")
                        .small()
                        .outline()
                        .label("Choose GMAT folder...")
                        .on_click(move |_, _, cx| {
                            let _ = shell.update(cx, |this, cx| this.choose_gmat_folder(cx));
                        })
                })),
        )
}

/// One row per common action that has a key. Keys are read from the live keymap.
fn shortcuts_page(window: &Window) -> SettingPage {
    let actions: [(&'static str, &dyn Action); 11] = [
        ("New mission", &NewMission),
        ("Open mission", &OpenMission),
        ("Save script", &SaveScript),
        ("Run mission", &RunMission),
        ("Stop run", &StopRun),
        ("Close tab", &CloseTab),
        ("Show or hide the left panel", &ToggleLeftPanel),
        ("Show or hide the agent panel", &ToggleAgentPanel),
        ("Show or hide the messages panel", &ToggleMessagesPanel),
        ("Settings", &OpenSettings),
        ("Help", &OpenHelp),
    ];
    let mut group = SettingGroup::new()
        .title("Keys")
        .description("These keys are fixed in this version.");
    for (label, action) in actions {
        if let Some(stroke) = binding_of(window, action) {
            group = group.item(SettingItem::render(move |_, _, cx| {
                shortcut_row(label, stroke.clone(), cx.theme())
            }));
        }
    }
    SettingPage::new(SettingsSection::Shortcuts.label())
        .resettable(false)
        .group(group)
}

/// The first key bound to an action, or `None` when the action has no key.
fn binding_of(window: &Window, action: &dyn Action) -> Option<Keystroke> {
    let bindings = window.bindings_for_action(action);
    let first = bindings.first()?;
    first.keystrokes().first().map(|key| key.inner().clone())
}

/// The app data folder, with a button that shows it in Finder.
fn data_page() -> SettingPage {
    let folder: Option<PathBuf> = default_settings_path()
        .ok()
        .and_then(|file| file.parent().map(Path::to_path_buf));
    let shown = folder
        .as_ref()
        .map_or_else(|| "Not set".to_owned(), |dir| dir.display().to_string());
    SettingPage::new(SettingsSection::Data.label())
        .resettable(false)
        .group(
            SettingGroup::new()
                .title("App data")
                .item(SettingItem::render(move |_, _, cx| {
                    info_row("Folder", shown.clone(), cx.theme())
                }))
                .item(SettingItem::render(move |_, _, _| {
                    let reveal = folder.clone();
                    Button::new("settings-show-data")
                        .small()
                        .outline()
                        .label("Show in Finder")
                        .on_click(move |_, _, cx| {
                            if let Some(dir) = &reveal {
                                cx.reveal_path(dir);
                            }
                        })
                })),
        )
}

/// The app version, the GMAT reference and the licence.
fn about_page() -> SettingPage {
    let version = env!("CARGO_PKG_VERSION").to_owned();
    SettingPage::new(SettingsSection::About.label())
        .resettable(false)
        .group(
            SettingGroup::new()
                .title("Version")
                .item(SettingItem::render(move |_, _, cx| {
                    info_row("App version", version.clone(), cx.theme())
                }))
                .item(SettingItem::render(move |_, _, cx| {
                    info_row("GMAT reference", "R2026a".to_owned(), cx.theme())
                }))
                .item(SettingItem::render(move |_, _, cx| {
                    info_row("Licence", "Apache 2.0".to_owned(), cx.theme())
                })),
        )
}

/// A label on the left and its value on the right.
fn info_row(label: &'static str, value: String, theme: &Theme) -> AnyElement {
    h_flex()
        .w_full()
        .min_w_0()
        .justify_between()
        .gap(px(SPACE_3))
        .px(px(SPACE_3))
        .py(px(SPACE_2))
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(label),
        )
        .child(
            div()
                .min_w_0()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.foreground)
                .child(value),
        )
        .into_any_element()
}

/// One action's name on the left and its key on the right.
fn shortcut_row(label: &'static str, stroke: Keystroke, theme: &Theme) -> AnyElement {
    h_flex()
        .w_full()
        .min_w_0()
        .justify_between()
        .gap(px(SPACE_3))
        .px(px(SPACE_3))
        .py(px(SPACE_2))
        .child(
            div()
                .min_w_0()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.foreground)
                .child(label),
        )
        .child(Kbd::new(stroke))
        .into_any_element()
}
