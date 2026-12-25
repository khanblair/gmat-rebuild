//! Tests for the Settings dialog: its sections, the bounds of its controls at 960x640, the
//! choices that apply at once and the keys that open and close it.

use std::sync::Arc;

use gpui_kit::{
    AppContext as _, ElementId, Entity, Modifiers, TestAppContext, VisualTestContext, base::Root,
    component::ActiveTheme as _, px, size, test::TestWindowExt as _,
};
use ui::components::{PermissionMode, PermissionRuleRow};
use ui::kit::display_prefs;

use crate::{
    actions,
    panels::settings_overlay::{SettingsScreen, SettingsSection},
    shell::MainWindow,
    ui_settings::{self, NewChatMode, ThemeChoice},
    update_check::{RELEASES_URL, UpdateSource, UpdateStatus, tests::signed_release},
};

/// The id of the screen's own surface. Every control must sit inside it.
const FRAME: &str = "provider-settings-dialog-frame";

pub(crate) fn open_main_window(
    cx: &mut TestAppContext,
) -> (Entity<MainWindow>, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        actions::bind_keys(cx);
        cx.set_reduce_motion(true);
    });

    let mut shell: Option<Entity<MainWindow>> = None;
    let (_, visual_cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| MainWindow::new(window, cx));
        shell = Some(view.clone());
        Root::new(view, window, cx)
    });
    // The smallest window the screen must work in.
    visual_cx.simulate_resize(size(px(960.0), px(640.0)));
    settle(visual_cx);

    (shell.expect("main window created"), visual_cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

/// Opens the Settings screen on `section`, as the Agent menu and the shortcut do.
fn open_dialog(shell: &Entity<MainWindow>, cx: &mut VisualTestContext, section: SettingsSection) {
    shell.update_in(cx, |this, window, cx| {
        this.open_settings_dialog(section, window, cx);
    });
    settle(cx);
}

/// The page the screen shows now.
fn shown(shell: &Entity<MainWindow>, cx: &mut VisualTestContext) -> SettingsSection {
    cx.update(|_, app| shell.read(app).settings.shown())
}

/// Clicks the middle of the element with `id`.
fn click(cx: &mut VisualTestContext, id: impl Into<ElementId>) {
    let id = id.into();
    let at = cx.update(|window, _| window.find(id).bounds().center());
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

/// Fails unless the control with `id` lies wholly inside the screen's frame.
fn assert_inside_frame(cx: &mut VisualTestContext, id: impl Into<ElementId>) {
    let id = id.into();
    cx.update(|window, _| {
        let frame = window.find(FRAME).bounds();
        let inner = window.find(id.clone()).bounds();
        assert!(
            inner.left() >= frame.left()
                && inner.right() <= frame.right()
                && inner.top() >= frame.top()
                && inner.bottom() <= frame.bottom(),
            "{id:?} is at {inner:?}, outside the dialog at {frame:?}"
        );
    });
}

#[test]
fn sections_are_listed_in_order() {
    let labels: Vec<&str> = SettingsSection::ALL.iter().map(|s| s.label()).collect();
    assert_eq!(
        labels,
        [
            "Appearance",
            "Editor",
            "Agent",
            "Providers",
            "Permissions",
            "GMAT engine",
            "Shortcuts",
            "Data",
            "Updates",
            "About",
        ]
    );
}

#[gpui_kit::test]
fn each_list_entry_opens_its_section(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    open_dialog(&shell, cx, SettingsSection::Appearance);
    for section in SettingsSection::ALL {
        assert_inside_frame(cx, section.nav_id());
        click(cx, section.nav_id());
        assert_eq!(shown(&shell, cx), section);
    }
    // The keyboard is on the list now, and Escape still closes.
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!cx.update(|_, app| shell.read(app).provider_settings_open));
}

#[gpui_kit::test]
fn appearance_controls_sit_inside_the_screen(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    open_dialog(&shell, cx, SettingsSection::Appearance);
    for id in ["settings-theme", "settings-density"] {
        assert_inside_frame(cx, (id, 0usize));
        assert_inside_frame(cx, (id, 1usize));
    }
    assert_inside_frame(cx, ("settings-theme", 2usize));
}

#[gpui_kit::test]
fn editor_and_agent_controls_sit_inside_the_screen(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    open_dialog(&shell, cx, SettingsSection::Editor);
    for ix in 0..3usize {
        assert_inside_frame(cx, ("settings-font-size", ix));
    }
    assert_inside_frame(cx, "settings-line-numbers");
    assert_inside_frame(cx, ("settings-script-names", 1usize));
    open_dialog(&shell, cx, SettingsSection::Agent);
    for id in [
        "settings-new-chat-mode",
        "settings-thinking-effort",
        "settings-thinking-rows",
    ] {
        assert_inside_frame(cx, id);
    }
}

#[gpui_kit::test]
fn providers_section_sits_inside_the_screen(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    open_dialog(&shell, cx, SettingsSection::Providers);
    assert_inside_frame(cx, "provider-settings");
}

#[gpui_kit::test]
fn permissions_controls_sit_inside_the_screen(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    open_dialog(&shell, cx, SettingsSection::Permissions);
    // Opening the section reads the rules again, so the row is set afterwards.
    shell.update(cx, |this, cx| {
        this.agent.permissions.rows.rules = vec![PermissionRuleRow {
            action: "run".to_owned(),
            rule: Some("allow"),
            can_loosen: true,
            risk: "Edit",
        }];
        cx.notify();
    });
    settle(cx);
    for ix in 0..5usize {
        assert_inside_frame(cx, ("settings-mode", ix));
    }
    assert_inside_frame(cx, "rule-run");
}

#[gpui_kit::test]
fn the_close_button_sits_inside_the_screen_on_every_page(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    for section in SettingsSection::ALL {
        open_dialog(&shell, cx, section);
        assert_inside_frame(cx, "provider-settings-close");
        assert_eq!(shown(&shell, cx), section);
        let close = cx.update(|window, _| window.find("provider-settings-close").bounds().center());
        cx.simulate_click(close, Modifiers::default());
        settle(cx);
        let open = cx.update(|_, app| shell.read(app).provider_settings_open);
        assert!(!open, "{section:?} did not close");
    }
}

#[gpui_kit::test]
fn the_settings_key_opens_the_appearance_page(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    cx.simulate_keystrokes("cmd-,");
    settle(cx);
    let open = cx.update(|_, app| shell.read(app).provider_settings_open);
    assert!(open, "cmd-, did not open the settings");
    assert_eq!(shown(&shell, cx), SettingsSection::Appearance);
}

#[gpui_kit::test]
fn the_provider_button_opens_the_providers_page(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    shell.update_in(cx, |this, window, cx| {
        this.open_provider_settings(window, cx)
    });
    settle(cx);
    assert_eq!(shown(&shell, cx), SettingsSection::Providers);
}

#[gpui_kit::test]
fn escape_closes_the_screen_from_every_page(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    for section in SettingsSection::ALL {
        open_dialog(&shell, cx, section);
        cx.simulate_keystrokes("escape");
        settle(cx);
        let open = cx.update(|_, app| shell.read(app).provider_settings_open);
        assert!(!open, "Escape did not close the {section:?} page");
    }
}

#[gpui_kit::test]
fn choosing_dark_switches_the_theme_at_once(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    shell.update(cx, |this, cx| this.set_theme_choice(ThemeChoice::Dark, cx));
    settle(cx);
    let dark = cx.update(|_, app| app.theme().is_dark());
    assert!(dark, "the theme did not change to dark");
}

#[gpui_kit::test]
fn the_agent_menu_item_opens_the_providers_page(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    cx.dispatch_action(actions::OpenProviderSettings);
    settle(cx);
    assert_eq!(shown(&shell, cx), SettingsSection::Providers);
}

#[gpui_kit::test]
fn the_website_button_opens_the_project_site(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    open_dialog(&shell, cx, SettingsSection::About);
    let button = cx.update(|window, _| window.find("settings-about-website").bounds().center());
    cx.simulate_click(button, Modifiers::default());
    settle(cx);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://khanblair.github.io/gmat-rebuild/")
    );
}

#[gpui_kit::test]
fn the_source_button_opens_the_repository(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    open_dialog(&shell, cx, SettingsSection::About);
    let button = cx.update(|window, _| window.find("settings-about-source").bounds().center());
    cx.simulate_click(button, Modifiers::default());
    settle(cx);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://github.com/khanblair/gmat-rebuild")
    );
}

#[gpui_kit::test]
fn a_click_on_dark_switches_the_theme(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    open_dialog(&shell, cx, SettingsSection::Appearance);
    click(cx, ("settings-theme", 2usize));
    assert!(cx.update(|_, app| app.theme().is_dark()));
}

#[gpui_kit::test]
fn density_font_size_and_line_numbers_apply_at_once(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    open_dialog(&shell, cx, SettingsSection::Appearance);
    click(cx, ("settings-density", 1usize));
    assert!(cx.update(|_, app| display_prefs(app).compact));
    open_dialog(&shell, cx, SettingsSection::Editor);
    click(cx, ("settings-font-size", 2usize));
    click(cx, "settings-line-numbers");
    let prefs = cx.update(|_, app| display_prefs(app));
    assert!((prefs.editor_font_size - 14.0).abs() < f32::EPSILON);
    assert!(!prefs.line_numbers);
}

#[gpui_kit::test]
fn a_click_saves_the_setting(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    let folder =
        std::env::temp_dir().join(format!("gmat-settings-click-{}", updater::unique_suffix()));
    let path = folder.join("ui-settings.json");
    shell.update(cx, |this, _| {
        this.resource_book.ui_settings_path = Some(path.clone());
    });
    open_dialog(&shell, cx, SettingsSection::Agent);
    click(cx, "settings-thinking-rows");
    let saved = ui_settings::load(&path).expect("saved file loads");
    assert!(!saved.thinking_rows);
    assert!(!cx.update(|_, app| display_prefs(app).thinking_rows));
    let _ = std::fs::remove_dir_all(&folder);
}

#[gpui_kit::test]
fn ask_for_new_chats_changes_the_mode_at_once_and_bypass_is_not_offered(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    shell.update(cx, |this, cx| {
        this.choose_permission_mode(PermissionMode::Auto, cx);
    });
    settle(cx);
    assert_eq!(
        cx.update(|_, app| shell.read(app).agent.mode),
        PermissionMode::Auto
    );
    shell.update(cx, |this, cx| {
        this.apply_new_chat_defaults(cx);
    });
    settle(cx);
    assert_eq!(
        cx.update(|_, app| shell.read(app).agent.mode),
        PermissionMode::Auto
    );
    shell.update(cx, |this, cx| {
        this.change_settings(|prefs| prefs.new_chat_mode = NewChatMode::Ask, cx);
        this.apply_new_chat_defaults(cx);
    });
    settle(cx);
    assert_eq!(
        cx.update(|_, app| shell.read(app).agent.mode),
        PermissionMode::Ask
    );
    let offered: Vec<&str> = NewChatMode::ALL.iter().map(|mode| mode.label()).collect();
    assert_eq!(offered, ["Keep the current mode", "Ask"]);
}

#[gpui_kit::test]
fn the_mode_in_permissions_changes_the_chat_mode(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    open_dialog(&shell, cx, SettingsSection::Permissions);
    click(cx, ("settings-mode", PermissionMode::ReadOnly.index()));
    let mode = cx.update(|_, app| shell.read(app).agent.mode);
    assert_eq!(mode, PermissionMode::ReadOnly);
}

#[gpui_kit::test]
fn a_plugin_box_turns_the_plugin_off_and_on(cx: &mut TestAppContext) {
    // A saved choice reaches the hosts as soon as it is read, before any window. It is checked
    // in this test because the list of turned-off plugins is shared by the whole process.
    let saved = std::env::temp_dir().join(format!("plugins-at-start-{}.json", std::process::id()));
    std::fs::write(&saved, r#"{"plugins_off": ["libSavedBeforeStart"]}"#).expect("write");
    let screen = SettingsScreen::load_from(Some(&saved));
    assert_eq!(screen.prefs.plugins_off, ["libSavedBeforeStart"]);
    assert_eq!(app_core::plugins_off(), ["libSavedBeforeStart"]);
    std::fs::remove_file(&saved).expect("remove");
    app_core::set_plugins_off(&[]);
    let (shell, cx) = open_main_window(cx);
    open_dialog(&shell, cx, SettingsSection::GmatEngine);
    // A name no engine lists: the list of turned-off plugins is shared by the whole process.
    shell.update(cx, |this, cx| {
        this.settings.engine.plugins = vec!["libOnlyInThisTest".to_owned()];
        cx.notify();
    });
    settle(cx);
    click(cx, "settings-plugin-libOnlyInThisTest");
    let off = cx.update(|_, app| shell.read(app).settings.prefs.plugins_off.clone());
    assert_eq!(off, ["libOnlyInThisTest"]);
    assert_eq!(app_core::plugins_off(), ["libOnlyInThisTest"]);
    click(cx, "settings-plugin-libOnlyInThisTest");
    assert!(cx.update(|_, app| shell.read(app).settings.prefs.plugins_off.is_empty()));
    assert!(app_core::plugins_off().is_empty());
}

#[gpui_kit::test]
fn a_build_without_an_update_key_cannot_check(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    open_dialog(&shell, cx, SettingsSection::Updates);
    // The test source panics on any fetch.
    click(cx, "settings-check-now");
    let status = cx.update(|_, app| shell.read(app).settings.update.clone());
    assert_eq!(status, UpdateStatus::NotChecked);
    assert_inside_frame(cx, "settings-update-status");
}

#[gpui_kit::test]
fn check_now_shows_a_newer_version_and_opens_the_releases_page(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    let (transport, key) = signed_release("999.0.0");
    cx.update(|_, app| {
        app.set_global(UpdateSource {
            transport: Arc::new(transport),
            key: Ok(Some(key)),
        });
    });
    open_dialog(&shell, cx, SettingsSection::Updates);
    click(cx, "settings-check-now");
    let status = cx.update(|_, app| shell.read(app).settings.update.clone());
    assert_eq!(status, UpdateStatus::Available("999.0.0".to_owned()));
    click(cx, "settings-open-releases");
    assert_eq!(cx.opened_url().as_deref(), Some(RELEASES_URL));
}

#[gpui_kit::test]
fn the_check_at_start_follows_the_setting(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    let (transport, key) = signed_release("999.0.0");
    let transport = Arc::new(transport);
    cx.update(|_, app| {
        app.set_global(UpdateSource {
            transport: transport.clone(),
            key: Ok(Some(key)),
        });
    });
    shell.update(cx, |this, cx| {
        this.settings.prefs.check_updates = false;
        this.check_updates_at_start(cx);
    });
    settle(cx);
    assert!(transport.asked.lock().expect("list").is_empty());
    shell.update(cx, |this, cx| {
        this.settings.prefs.check_updates = true;
        this.check_updates_at_start(cx);
    });
    settle(cx);
    let asked = transport.asked.lock().expect("list").len();
    // A driver build makes no check at start.
    assert_eq!(asked, if cfg!(feature = "driver") { 0 } else { 2 });
}

#[gpui_kit::test]
fn the_gmat_folder_can_be_chosen_while_settings_is_open(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    open_dialog(&shell, cx, SettingsSection::GmatEngine);
    let blocked = cx.update(|_, app| shell.read(app).gmat_choice_blocked());
    assert!(
        !blocked,
        "the choice on this page is not blocked by the page"
    );
}
