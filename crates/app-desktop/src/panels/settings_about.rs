//! The About page of the Settings screen: the app icon and name, the version rows, and two
//! buttons that open the project website and its source code in the default browser.

use std::sync::Arc;

use gpui_kit::{
    Image, ImageFormat, IntoElement, ParentElement, Styled,
    component::{
        ActiveTheme as _, Sizable as _, Theme,
        button::Button,
        h_flex,
        setting::{SettingGroup, SettingItem, SettingPage},
    },
    div, img, px,
};
use ui::tokens::{SPACE_3, TYPE_HEAD_LINE, TYPE_HEAD_SIZE};

use crate::panels::settings_overlay::SettingsSection;
use crate::panels::settings_pages::info_row;

/// The app icon, embedded in the binary.
const ICON_SVG: &[u8] = include_bytes!("../../../../assets/brand/periapsis.svg");
/// The edge of the icon on the About page, in points.
const ICON_SIZE: f32 = 64.0;
/// The project website, opened by the Website button.
pub(crate) const WEBSITE_URL: &str = "https://khanblair.github.io/gmat-rebuild/";
/// The source repository, opened by the Source code button.
pub(crate) const SOURCE_URL: &str = "https://github.com/khanblair/gmat-rebuild";

/// The app version, the GMAT reference and the licence, with the icon and the link buttons.
pub(crate) fn about_page() -> SettingPage {
    let version = env!("CARGO_PKG_VERSION").to_owned();
    let icon = Arc::new(Image::from_bytes(ImageFormat::Svg, ICON_SVG.to_vec()));
    SettingPage::new(SettingsSection::About.label())
        .resettable(false)
        .group(
            SettingGroup::new()
                .title("Periapsis")
                .item(SettingItem::render(move |_, _, cx| {
                    identity_row(icon.clone(), cx.theme())
                })),
        )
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
        .group(
            SettingGroup::new()
                .title("Links")
                .item(SettingItem::render(move |_, _, _| link_buttons())),
        )
}

/// The icon on the left and the app name beside it.
fn identity_row(icon: Arc<Image>, theme: &Theme) -> gpui_kit::AnyElement {
    h_flex()
        .w_full()
        .min_w_0()
        .gap(px(SPACE_3))
        .px(px(SPACE_3))
        .child(img(icon).w(px(ICON_SIZE)).h(px(ICON_SIZE)).flex_shrink_0())
        .child(
            div()
                .min_w_0()
                .text_size(px(TYPE_HEAD_SIZE))
                .line_height(px(TYPE_HEAD_LINE))
                .text_color(theme.foreground)
                .child("Periapsis"),
        )
        .into_any_element()
}

/// The Website and Source code buttons. Each opens its address in the default browser.
fn link_buttons() -> gpui_kit::AnyElement {
    h_flex()
        .w_full()
        .gap(px(SPACE_3))
        .px(px(SPACE_3))
        .child(
            Button::new("settings-about-website")
                .small()
                .outline()
                .label("Website")
                .on_click(|_, _, cx| cx.open_url(WEBSITE_URL)),
        )
        .child(
            Button::new("settings-about-source")
                .small()
                .outline()
                .label("Source code")
                .on_click(|_, _, cx| cx.open_url(SOURCE_URL)),
        )
        .into_any_element()
}
