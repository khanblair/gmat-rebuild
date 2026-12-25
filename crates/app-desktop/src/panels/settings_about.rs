//! The About section of Settings: the name and version, what the app is, and buttons that open
//! the website, the source code and the licences.

use std::path::PathBuf;

use gpui_kit::{
    AnyElement, App, Context, FontWeight, IntoElement as _, ParentElement as _, Styled as _,
    component::{ActiveTheme as _, button::Button, h_flex, v_flex},
    div, px,
};
use ui::tokens::{TYPE_BODY_SIZE, TYPE_HEAD_LINE, TYPE_HEAD_SIZE};

use crate::gmat_install::SUPPORTED_VERSION;
use crate::shell::MainWindow;

/// The project website, opened by the Website button.
pub(crate) const WEBSITE_URL: &str = "https://khanblair.github.io/gmat-rebuild/";
/// The source repository, opened by the Source code button.
pub(crate) const SOURCE_URL: &str = "https://github.com/khanblair/gmat-rebuild";
/// The licence notices as the repository holds them, for a build outside an app bundle.
const NOTICES_URL: &str = "https://github.com/khanblair/gmat-rebuild/blob/main/NOTICE";
/// The notices file, from the app binary's folder inside the app bundle.
const BUNDLED_NOTICES: &str = "../Resources/THIRD-PARTY-NOTICES.txt";

pub(crate) fn about_page(_: &MainWindow, cx: &mut Context<MainWindow>) -> AnyElement {
    let theme = cx.theme();
    v_flex()
        .w_full()
        .max_w(px(520.0))
        .gap(px(8.0))
        .text_size(px(TYPE_BODY_SIZE))
        .child(
            div()
                .text_size(px(TYPE_HEAD_SIZE))
                .line_height(px(TYPE_HEAD_LINE))
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("Periapsis {}", env!("CARGO_PKG_VERSION"))),
        )
        .child(div().whitespace_normal().child(format!(
            "A Mac workbench for space mission design. It runs the engine of NASA's General \
             Mission Analysis Tool (GMAT) {SUPPORTED_VERSION} behind a native interface, with an \
             agent that can write, run and check missions."
        )))
        .child(
            div()
                .whitespace_normal()
                .text_color(theme.muted_foreground)
                .child(
                    "Periapsis is not a NASA product. GMAT is open source software from NASA \
                     Goddard Space Flight Center. Periapsis is licensed under Apache 2.0.",
                ),
        )
        .child(link_buttons())
        .into_any_element()
}

fn bundled_notices() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let notices = exe.parent()?.join(BUNDLED_NOTICES);
    notices.is_file().then_some(notices)
}

/// Opens the bundled notices file, or the repository's notice when there is none.
fn open_notices(cx: &mut App) {
    match bundled_notices() {
        Some(path) => cx.open_with_system(&path),
        None => cx.open_url(NOTICES_URL),
    }
}

fn link_buttons() -> gpui_kit::Div {
    h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(8.0))
        .pt(px(6.0))
        .child(
            Button::new("settings-about-website")
                .outline()
                .label("Website")
                .on_click(|_, _, cx| cx.open_url(WEBSITE_URL)),
        )
        .child(
            Button::new("settings-about-source")
                .outline()
                .label("Source code")
                .on_click(|_, _, cx| cx.open_url(SOURCE_URL)),
        )
        .child(
            Button::new("settings-about-licences")
                .outline()
                .label("Licences and notices")
                .on_click(|_, _, cx| open_notices(cx)),
        )
}
