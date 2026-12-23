//! The Settings screen: one full-window frame with a title row, a close button and the toolkit's
//! settings view. The view has a sidebar with a search field, and the page in use on the right.
//! The pages themselves are in `settings_pages.rs`.

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Role, StatefulInteractiveElement as _, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        setting::{Settings, SettingsState},
    },
    div, px,
};
use ui::tokens::{SPACE_3, SPACE_4, TYPE_TITLE_SIZE};

use super::settings_pages::settings_pages;
use crate::shell::MainWindow;

/// Width of the sidebar with the page list and the search field.
const SIDEBAR_WIDTH: f32 = 200.0;

/// The pages of the Settings screen, in the order the sidebar lists them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsSection {
    #[default]
    Appearance,
    Providers,
    Permissions,
    GmatEngine,
    Shortcuts,
    Data,
    About,
}

impl SettingsSection {
    /// Every page, in sidebar order.
    pub const ALL: [SettingsSection; 7] = [
        SettingsSection::Appearance,
        SettingsSection::Providers,
        SettingsSection::Permissions,
        SettingsSection::GmatEngine,
        SettingsSection::Shortcuts,
        SettingsSection::Data,
        SettingsSection::About,
    ];

    /// The text of the page's entry in the sidebar.
    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "Appearance",
            SettingsSection::Providers => "Providers",
            SettingsSection::Permissions => "Permissions",
            SettingsSection::GmatEngine => "GMAT engine",
            SettingsSection::Shortcuts => "Shortcuts",
            SettingsSection::Data => "Data",
            SettingsSection::About => "About",
        }
    }

    /// The index of the page in the Settings view, which lists the pages in `ALL` order.
    pub fn page_ix(self) -> usize {
        Self::ALL
            .iter()
            .position(|section| *section == self)
            .unwrap_or(0)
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
    /// `None` while the check runs. Otherwise `Ok` when both paths can be used, or the reason.
    pub(crate) status: Option<Result<(), String>>,
}

/// The state of the Settings screen: the page in use, the toolkit state that shows it, and the
/// GMAT engine check.
#[derive(Default)]
pub struct SettingsScreen {
    pub(crate) engine: EngineView,
    state: Option<Entity<SettingsState>>,
}

impl SettingsScreen {
    /// The page on display. It follows the sidebar, so a click there is read back here.
    pub(crate) fn shown(&self, cx: &App) -> SettingsSection {
        self.state
            .as_ref()
            .and_then(|state| {
                let page_ix = state.read(cx).selected_index().page_ix;
                SettingsSection::ALL.get(page_ix).copied()
            })
            .unwrap_or_default()
    }

    /// The toolkit state that holds the page in use. It is created the first time it is needed.
    pub(crate) fn state(
        &mut self,
        window: &mut Window,
        cx: &mut Context<MainWindow>,
    ) -> Entity<SettingsState> {
        self.state
            .get_or_insert_with(|| cx.new(|cx| SettingsState::new(window, cx)))
            .clone()
    }

    /// The toolkit state, if the screen has been opened at least once.
    fn existing_state(&self) -> Option<Entity<SettingsState>> {
        self.state.clone()
    }
}

/// Renders the Settings screen over the whole window. It has no dim margin around it.
pub(crate) fn render_settings_overlay(
    view: &MainWindow,
    window: &mut Window,
    cx: &mut Context<MainWindow>,
) -> AnyElement {
    let Some(state) = view.settings.existing_state() else {
        return div().into_any_element();
    };
    let background = cx.theme().background;
    let header = render_dialog_header(view, cx);
    let pages = settings_pages(view, window, cx);
    let settings = Settings::new("settings-screen")
        .sidebar_width(px(SIDEBAR_WIDTH))
        .state(&state)
        .pages(pages);

    div()
        .id("provider-settings-overlay")
        .test_support()
        .absolute()
        .inset_0()
        .occlude()
        .bg(background)
        .child(
            div()
                .id("provider-settings-dialog-frame")
                .test_support()
                .role(Role::Dialog)
                .aria_label("Settings")
                .size_full()
                .min_h_0()
                .min_w_0()
                .flex()
                .flex_col()
                .occlude()
                .child(header)
                .child(div().flex_1().min_h_0().min_w_0().child(settings)),
        )
        .into_any_element()
}

/// The title and its close button. Escape also closes the screen.
fn render_dialog_header(
    view: &MainWindow,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement + use<> {
    let close_focus = view.provider_settings().read(cx).close_focus().clone();
    let theme = cx.theme();
    let title = div()
        .text_size(px(TYPE_TITLE_SIZE))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.foreground)
        .child("Settings");
    let (muted, border) = (theme.muted, theme.border);
    let close = Button::new("provider-settings-close")
        .small()
        .ghost()
        .icon(LucideIcon::Close)
        .tooltip("Close settings (Esc)")
        .accessibility_label("Close settings")
        .track_focus(&close_focus)
        .tab_stop(true)
        .on_click(cx.listener(|this, _, window, cx| {
            this.close_provider_settings(window, cx);
        }));
    h_flex()
        .w_full()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .gap(px(SPACE_3))
        .px(px(SPACE_4))
        .py(px(SPACE_3))
        .bg(muted)
        .border_b_1()
        .border_color(border)
        .child(title)
        .child(close)
}
