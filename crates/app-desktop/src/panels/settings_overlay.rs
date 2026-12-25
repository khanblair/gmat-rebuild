//! The Settings screen: a dialog over a scrim, with the list of sections on the left and the
//! section in use on the right. The sections are drawn by `settings_pages.rs` and the modules it
//! calls.

use std::path::{Path, PathBuf};

use gpui_kit::{
    AnyElement, App, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Role, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Sizable as _, Size,
        button::{Button, ButtonCustomVariant, ButtonVariant, ButtonVariants as _},
        h_flex,
        scroll::ScrollableElement as _,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use ui::icons::Glyph;
use ui::kit::icon_button;
use ui::tokens::{RADIUS_CONTROL, RADIUS_DIALOG, TYPE_BODY_SIZE, TYPE_DENSE_SIZE, TYPE_TITLE_SIZE};

use super::settings_data::DataView;
use super::settings_pages::section_body;
use crate::settings_apply::SaveOrder;
use crate::shell::MainWindow;
use crate::ui_settings::{self, UiSettings};
use crate::update_check::UpdateStatus;

const DIALOG_WIDTH: f32 = 900.0;
const DIALOG_HEIGHT: f32 = 620.0;
/// The least space left around the dialog in a small window.
const DIALOG_MARGIN: f32 = 24.0;
const NAV_WIDTH: f32 = 210.0;
const HEADER_HEIGHT: f32 = 52.0;

/// The sections of the Settings screen, in the order the list shows them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsSection {
    #[default]
    Appearance,
    Editor,
    Agent,
    Providers,
    Permissions,
    GmatEngine,
    Shortcuts,
    Data,
    Updates,
    About,
}

impl SettingsSection {
    /// Every section, in list order.
    pub const ALL: [SettingsSection; 10] = [
        SettingsSection::Appearance,
        SettingsSection::Editor,
        SettingsSection::Agent,
        SettingsSection::Providers,
        SettingsSection::Permissions,
        SettingsSection::GmatEngine,
        SettingsSection::Shortcuts,
        SettingsSection::Data,
        SettingsSection::Updates,
        SettingsSection::About,
    ];

    /// The text of the section's entry in the list, and its title.
    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "Appearance",
            SettingsSection::Editor => "Editor",
            SettingsSection::Agent => "Agent",
            SettingsSection::Providers => "Providers",
            SettingsSection::Permissions => "Permissions",
            SettingsSection::GmatEngine => "GMAT engine",
            SettingsSection::Shortcuts => "Shortcuts",
            SettingsSection::Data => "Data",
            SettingsSection::Updates => "Updates",
            SettingsSection::About => "About",
        }
    }

    /// The element id of the section's entry in the list.
    pub(crate) fn nav_id(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "settings-nav-appearance",
            SettingsSection::Editor => "settings-nav-editor",
            SettingsSection::Agent => "settings-nav-agent",
            SettingsSection::Providers => "settings-nav-providers",
            SettingsSection::Permissions => "settings-nav-permissions",
            SettingsSection::GmatEngine => "settings-nav-engine",
            SettingsSection::Shortcuts => "settings-nav-shortcuts",
            SettingsSection::Data => "settings-nav-data",
            SettingsSection::Updates => "settings-nav-updates",
            SettingsSection::About => "settings-nav-about",
        }
    }
}

/// What the GMAT engine page shows: the paths in use and the result of checking them.
#[derive(Clone, Debug, Default)]
pub(crate) struct EngineView {
    /// The engine host path, or `None` when it is not set.
    pub(crate) host: Option<String>,
    /// The GMAT folder path, or `None` when it is not set.
    pub(crate) engine: Option<String>,
    /// The GMAT install row: the install's folder, or why there is none.
    pub(crate) install: String,
    /// True when `install` is the folder of a usable install.
    pub(crate) install_found: bool,
    /// `None` while the check runs. Otherwise `Ok` when both paths can be used, or the reason.
    pub(crate) status: Option<Result<(), String>>,
    /// The plugins the engine's startup file lists, read with the check.
    pub(crate) plugins: Vec<String>,
}

/// The state of the Settings screen: the section in use, the saved settings and what the
/// sections read in the background.
#[derive(Default)]
pub struct SettingsScreen {
    pub(crate) section: SettingsSection,
    pub(crate) engine: EngineView,
    /// The saved settings, as they are applied. Theme and field script names are held by the
    /// resource book; `current_settings` puts the two together.
    pub(crate) prefs: UiSettings,
    pub(crate) saves: SaveOrder,
    pub(crate) update: UpdateStatus,
    pub(crate) data: DataView,
    /// Why the settings file could not be read, shown above every section.
    pub(crate) file_problem: Option<String>,
    /// The mode file the window writes while no mission is open. `None` in tests.
    pub(crate) mode_file: Option<PathBuf>,
}

impl SettingsScreen {
    /// The screen with the saved settings. A missing file gives the defaults.
    pub(crate) fn load() -> Self {
        let mut screen = Self::load_from(ui_settings::default_path().as_deref());
        // Tests never touch the user's mode file.
        if !cfg!(test) {
            screen.mode_file = crate::agent_permissions::default_permission_mode_path().ok();
        }
        screen
    }

    /// Reads the saved choices. A host can start while the window is still being built, so the
    /// saved plugin choice is set here and not in a later step.
    pub(crate) fn load_from(path: Option<&Path>) -> Self {
        let saved = path.map(ui_settings::load_saved).unwrap_or_default();
        let (prefs, file_problem) = (saved.settings, saved.problem);
        // Only a saved choice changes what hosts start with.
        if !prefs.plugins_off.is_empty() {
            app_core::set_plugins_off(&prefs.plugins_off);
        }
        Self {
            prefs,
            file_problem,
            ..Self::default()
        }
    }

    /// The section on display.
    pub(crate) fn shown(&self) -> SettingsSection {
        self.section
    }
}

/// Renders the Settings dialog over a scrim. The scrim blocks the window below. A click on it
/// does not close the dialog, so a typed key is not lost by a stray click.
pub(crate) fn render_settings_overlay(
    view: &MainWindow,
    window: &mut Window,
    cx: &mut Context<MainWindow>,
) -> AnyElement {
    let viewport = window.viewport_size();
    let width = DIALOG_WIDTH.min(f32::from(viewport.width) - 2.0 * DIALOG_MARGIN);
    let height = DIALOG_HEIGHT.min(f32::from(viewport.height) - 2.0 * DIALOG_MARGIN);
    let nav = render_nav(view, cx);
    let content = render_content(view, window, cx);
    let theme = cx.theme();

    div()
        .id("provider-settings-overlay")
        .test_support()
        .absolute()
        .inset_0()
        .occlude()
        .bg(theme.overlay)
        .flex()
        .items_center()
        .justify_center()
        .child(
            h_flex()
                .id("provider-settings-dialog-frame")
                .test_support()
                .role(Role::Dialog)
                .aria_label("Settings")
                .w(px(width))
                .h(px(height))
                .items_stretch()
                .overflow_hidden()
                .bg(theme.background)
                .border_1()
                .border_color(theme.border)
                .rounded(px(RADIUS_DIALOG))
                .shadow_lg()
                .child(nav)
                .child(content),
        )
        .into_any_element()
}

/// The list of sections, under the dialog's name.
fn render_nav(view: &MainWindow, cx: &mut Context<MainWindow>) -> impl IntoElement + use<> {
    let shown = view.settings.shown();
    let entries: Vec<AnyElement> = SettingsSection::ALL
        .into_iter()
        .map(|section| nav_entry(section, section == shown, cx))
        .collect();
    let theme = cx.theme();
    v_flex()
        .id("settings-nav")
        .w(px(NAV_WIDTH))
        .flex_shrink_0()
        .h_full()
        .min_h_0()
        .bg(theme.secondary)
        // The dialog does not clip its children to its corners, so the list rounds its own.
        .rounded_tl(px(RADIUS_DIALOG - 1.0))
        .rounded_bl(px(RADIUS_DIALOG - 1.0))
        .border_r_1()
        .border_color(theme.border)
        .child(
            v_flex()
                .id("settings-nav-list")
                .size_full()
                .overflow_y_scroll()
                .px(px(8.0))
                .py(px(14.0))
                .gap(px(2.0))
                .child(
                    div()
                        .px(px(10.0))
                        .pt(px(2.0))
                        .pb(px(10.0))
                        .text_size(px(TYPE_TITLE_SIZE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Settings"),
                )
                .children(entries),
        )
}

fn nav_entry(section: SettingsSection, on: bool, cx: &mut Context<MainWindow>) -> AnyElement {
    let label = section.label();
    // The shown entry gets a clear button, so hovering it does not paint over its tint.
    let variant = if on {
        ButtonVariant::Custom(ButtonCustomVariant::new(cx))
    } else {
        ButtonVariant::Ghost
    };
    let entry = Button::new(section.nav_id())
        .with_variant(variant)
        .with_size(Size::Large)
        .w_full()
        .h(px(30.0))
        .px(px(10.0))
        .justify_start()
        .rounded(px(RADIUS_CONTROL))
        .accessibility_label(label)
        .on_click(cx.listener(move |this, _, window, cx| {
            this.select_settings_section(section, window, cx);
        }))
        .child(div().w_full().text_size(px(TYPE_BODY_SIZE)).child(label));
    // The tint is on the holder: a custom button color would be painted at 20% only.
    let tint = cx.theme().list_active;
    div()
        .w_full()
        .flex_shrink_0()
        .rounded(px(RADIUS_CONTROL))
        .when(on, |holder| holder.bg(tint))
        .child(entry)
        .into_any_element()
}

/// The section's title and the close button over the section itself. Escape also closes.
fn render_content(
    view: &MainWindow,
    window: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement + use<> {
    let section = view.settings.shown();
    let close_focus = view.provider_settings().read(cx).close_focus().clone();
    let close = icon_button(
        "provider-settings-close",
        Glyph::Close,
        14.0,
        "Close settings",
    )
    .ghost()
    .track_focus(&close_focus)
    .tab_stop(true)
    .on_click(cx.listener(|this, _, window, cx| this.close_provider_settings(window, cx)));
    let body = section_body(view, section, window, cx);
    let header = h_flex()
        .w_full()
        .h(px(HEADER_HEIGHT))
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .pl(px(24.0))
        .pr(px(12.0))
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .text_size(px(TYPE_TITLE_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .child(section.label()),
        )
        .child(close);
    let scroller = if section == SettingsSection::Providers {
        // The providers view scrolls by itself, so it gets the body's full height.
        div()
            .size_full()
            .px(px(24.0))
            .py(px(20.0))
            .child(body)
            .into_any_element()
    } else {
        v_flex()
            .size_full()
            .overflow_y_scrollbar()
            .child(
                div()
                    .w_full()
                    .px(px(24.0))
                    .pt(px(20.0))
                    .pb(px(28.0))
                    .child(body),
            )
            .into_any_element()
    };
    v_flex()
        .flex_1()
        .min_w_0()
        .h_full()
        .min_h_0()
        .child(header)
        .children(file_problem(view, cx))
        .child(div().flex_1().min_h_0().min_w_0().child(scroller))
}

/// The notice that the saved settings could not be read, above whichever section is shown.
fn file_problem(view: &MainWindow, cx: &App) -> Option<AnyElement> {
    let text = view.settings.file_problem.clone()?;
    let notice = div()
        .id("settings-file-problem")
        .test_support()
        .role(Role::Status)
        .aria_label(text.clone())
        .w_full()
        .flex_shrink_0()
        .whitespace_normal()
        .px(px(24.0))
        .py(px(10.0))
        .border_b_1()
        .border_color(cx.theme().border)
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(cx.theme().danger)
        .child(text);
    Some(notice.into_any_element())
}
