//! Tests for the Settings screen: its pages, the bounds of its controls at 960x640, the theme
//! switch and the keys that open and close it.

use gpui_kit::{
    AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext, base::Root,
    component::ActiveTheme as _, px, size, test::TestWindowExt as _,
};
use ui::components::PermissionRuleRow;

use crate::{
    actions, panels::settings_overlay::SettingsSection, shell::MainWindow, ui_settings::ThemeChoice,
};

/// The id of the screen's own surface. Every control must sit inside it.
const FRAME: &str = "provider-settings-dialog-frame";

fn open_main_window(cx: &mut TestAppContext) -> (Entity<MainWindow>, &mut VisualTestContext) {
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
    cx.update(|_, app| shell.read(app).settings.shown(app))
}

/// Fails unless the control with `id` lies wholly inside the screen's frame.
fn assert_inside_frame(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, _| {
        let frame = window.find(FRAME).bounds();
        let inner = window.find(id).bounds();
        assert!(
            inner.left() >= frame.left()
                && inner.right() <= frame.right()
                && inner.top() >= frame.top()
                && inner.bottom() <= frame.bottom(),
            "{id} is at {inner:?}, outside the dialog at {frame:?}"
        );
    });
}

#[test]
fn pages_are_listed_in_sidebar_order() {
    let labels: Vec<&str> = SettingsSection::ALL.iter().map(|s| s.label()).collect();
    assert_eq!(
        labels,
        [
            "Appearance",
            "Providers",
            "Permissions",
            "GMAT engine",
            "Shortcuts",
            "Data",
            "About",
        ]
    );
}

#[test]
fn each_page_has_its_index_in_the_list() {
    for (ix, section) in SettingsSection::ALL.iter().enumerate() {
        assert_eq!(section.page_ix(), ix);
    }
}

#[gpui_kit::test]
fn appearance_controls_sit_inside_the_screen(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    open_dialog(&shell, cx, SettingsSection::Appearance);
    // A settings row is found through its item id; "btn" is the toolkit's dropdown button.
    for item in ["settings-theme", "settings-script-names"] {
        cx.update(|window, _| {
            let frame = window.find(FRAME).bounds();
            let button = window.within(item).find("btn").bounds();
            assert!(
                button.left() >= frame.left()
                    && button.right() <= frame.right()
                    && button.bottom() <= frame.bottom(),
                "{item} is at {button:?}, outside the screen at {frame:?}"
            );
        });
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
    shell.update(cx, |this, _| {
        this.agent.permissions.rows.rules = vec![PermissionRuleRow {
            action: "run".to_owned(),
            rule: Some("allow"),
            can_loosen: true,
        }];
    });
    open_dialog(&shell, cx, SettingsSection::Permissions);
    for id in [
        "rule-run-Clear",
        "rule-run-Refuse",
        "rule-run-Ask",
        "rule-run-Allow",
    ] {
        assert_inside_frame(cx, id);
    }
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
