//! The Data and Updates sections of Settings. Data shows what is stored and asks before this
//! workspace's runs are deleted with the chat (`settings_delete.rs`). Updates shows the version
//! and checks for a newer one.

use std::path::{Path, PathBuf};

use gpui_kit::{
    AnyElement, App, Context, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    component::{
        ActiveTheme as _, Disableable as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        h_flex, v_flex,
    },
    div, px,
};
use ui::AppExtraColors;
use ui::icons::Glyph;
use ui::tokens::{RADIUS_CARD, TYPE_DENSE_SIZE};

use super::settings_controls::{hint, mono, row, row_hint, rows};
use crate::gmat_install::SUPPORTED_VERSION;
use crate::run_config::default_settings_path;
use crate::shell::MainWindow;
use crate::update_check::{RELEASES_URL, UpdateStatus, update_source};

/// Where the app keeps a workspace's runs, under the workspace folder.
const RUNS_FOLDER: &str = ".gmat-rebuild/runs";

/// What the Data section knows and shows.
#[derive(Debug, Default)]
pub(crate) struct DataView {
    /// How many runs the workspace holds, or why that is not known. `None` while it is read.
    pub(crate) runs: Option<Result<usize, String>>,
    /// The confirmation is shown.
    pub(crate) confirm: bool,
    pub(crate) deleting: bool,
    /// What the last delete did, or why it failed.
    pub(crate) note: Option<Result<String, String>>,
}

pub(super) fn run_count(count: usize) -> String {
    if count == 1 {
        "1 run".to_owned()
    } else {
        format!("{count} runs")
    }
}

pub(crate) fn data_page(view: &MainWindow, cx: &mut Context<MainWindow>) -> AnyElement {
    rows()
        .child(row("Stored on this Mac", stored_block(view, cx)))
        .child(row("Delete", delete_block(view, cx)))
        .into_any_element()
}

fn app_data_folder() -> Option<PathBuf> {
    default_settings_path()
        .ok()
        .and_then(|file| file.parent().map(Path::to_path_buf))
}

/// The count of runs, the folders that hold the data and a button that shows the app's.
fn stored_block(view: &MainWindow, cx: &mut Context<MainWindow>) -> gpui_kit::Div {
    let counts = match &view.settings.data.runs {
        None => "Counting runs...".to_owned(),
        Some(Ok(count)) => format!(
            "{} in this workspace, and the current chat.",
            run_count(*count)
        ),
        Some(Err(reason)) => reason.clone(),
    };
    let muted = cx.theme().muted_foreground;
    let folder = app_data_folder();
    let shown = folder
        .as_ref()
        .map_or_else(|| "Not set".to_owned(), |dir| dir.display().to_string());
    let mut block = v_flex()
        .w_full()
        .items_start()
        .gap(px(4.0))
        .pt(px(4.0))
        .child(div().w_full().whitespace_normal().child(counts));
    if let Some(mission) = view
        .runner
        .as_ref()
        .and_then(|runner| runner.mission.as_ref())
    {
        let runs = mission.workspace.join(RUNS_FOLDER);
        block = block.child(mono(format!("Runs: {}", runs.display()), cx).text_color(muted));
    }
    block
        .child(mono(format!("App data: {shown}"), cx).text_color(muted))
        .child(
            Button::new("settings-show-data")
                .outline()
                .label("Show in Finder")
                .accessibility_label("Show the app data folder in Finder")
                .on_click(move |_, _, cx| {
                    if let Some(dir) = &folder {
                        cx.reveal_path(dir);
                    }
                }),
        )
}

/// The delete button, or the question that must be answered before anything is deleted.
fn delete_block(view: &MainWindow, cx: &mut Context<MainWindow>) -> gpui_kit::Div {
    let data = &view.settings.data;
    let mut block = v_flex().w_full().items_start().gap(px(8.0));
    if data.confirm {
        block = block.child(confirm_box(data, cx));
    } else {
        let danger = cx.theme().danger;
        let ready = matches!(data.runs, Some(Ok(_))) && !data.deleting;
        block = block.child(
            Button::new("settings-delete-data")
                .outline()
                .border_color(danger)
                .text_color(danger)
                .label("Delete this workspace's sessions and runs")
                .disabled(!ready)
                .on_click(cx.listener(|this, _, _, cx| this.ask_delete_data(cx))),
        );
    }
    match &data.note {
        Some(Ok(text)) => block.child(hint(text.clone(), cx)),
        Some(Err(reason)) => {
            let danger = cx.theme().danger;
            block.child(hint(reason.clone(), cx).text_color(danger))
        }
        None => block,
    }
}

fn confirm_box(data: &DataView, cx: &mut Context<MainWindow>) -> impl IntoElement + use<> {
    let count = match data.runs {
        Some(Ok(count)) => count,
        _ => 0,
    };
    let question = format!(
        "Delete {} of this workspace and the current chat?",
        run_count(count)
    );
    let (danger, background) = (cx.theme().danger, cx.theme().background);
    let fill = AppExtraColors::global(cx).map_or(cx.theme().muted, |extra| extra.err_bg);
    let panel = v_flex()
        .id("settings-delete-confirm")
        .test_support()
        .role(Role::Group)
        .aria_label(question.clone())
        .max_w_full()
        .bg(fill)
        .px(px(14.0))
        .py(px(12.0))
        .gap(px(8.0))
        .border_1()
        .border_color(danger)
        .rounded(px(RADIUS_CARD))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(question))
        .child(hint("This cannot be undone. The audit log stays.", cx))
        .child(
            h_flex()
                .gap(px(8.0))
                .child(
                    Button::new("settings-delete-cancel")
                        .outline()
                        .label("Cancel")
                        .disabled(data.deleting)
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_delete_data(cx))),
                )
                .child(
                    Button::new("settings-delete-confirm-button")
                        .danger()
                        .bg(danger)
                        .text_color(background)
                        .label("Delete")
                        .disabled(data.deleting)
                        .on_click(cx.listener(|this, _, window, cx| this.delete_data(window, cx))),
                ),
        );
    h_flex().w_full().min_w_0().child(panel)
}

pub(crate) fn updates_page(view: &MainWindow, cx: &mut Context<MainWindow>) -> AnyElement {
    let shell = cx.entity().downgrade();
    let at_start = Checkbox::new("settings-check-updates")
        .checked(view.settings.prefs.check_updates)
        .label("Check for a new version when Periapsis starts")
        .on_click(move |on, _, cx| {
            let on = *on;
            let _ = shell.update(cx, |this, cx| {
                this.change_settings(|prefs| prefs.check_updates = on, cx);
            });
        });
    let engine = view.engine_version().unwrap_or(SUPPORTED_VERSION);
    let version = format!(
        "Periapsis {}, GMAT {engine} engine",
        env!("CARGO_PKG_VERSION")
    );
    rows()
        .child(row("Check at start", at_start))
        .child(row("This version", div().child(version)))
        .child(row("", check_block(view, cx)))
        .child(row_hint(
            "Updates come from GitHub releases. The app installs nothing by itself: a newer \
             version is downloaded from the releases page.",
            cx,
        ))
        .into_any_element()
}

/// What to say about the last check: a mark, its color and the words. `configured` is false
/// for a build with no update key.
fn update_line(
    status: &UpdateStatus,
    configured: &Result<bool, &String>,
    cx: &App,
) -> (Option<Glyph>, Hsla, String) {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    match (status, configured) {
        (_, Ok(false)) => (
            Some(Glyph::Info),
            muted,
            "This build has no update key, so it cannot check.".to_owned(),
        ),
        (_, Err(reason)) => (Some(Glyph::Err), theme.danger, (*reason).clone()),
        (UpdateStatus::NotChecked, _) => (None, muted, String::new()),
        (UpdateStatus::Checking, _) => (Some(Glyph::Spin), muted, "Checking...".to_owned()),
        (UpdateStatus::UpToDate, _) => (
            Some(Glyph::Ok),
            theme.success,
            "You have the newest version.".to_owned(),
        ),
        (UpdateStatus::Available(version), _) => (
            Some(Glyph::Info),
            theme.info,
            format!("Periapsis {version} is available."),
        ),
        (UpdateStatus::Failed(reason), _) => (Some(Glyph::Err), theme.danger, reason.clone()),
    }
}

/// The words about the last check, announced to assistive tools when they change.
fn update_message(glyph: Option<Glyph>, color: Hsla, text: String) -> impl IntoElement {
    h_flex()
        .id("settings-update-status")
        .test_support()
        .role(Role::Status)
        .aria_label(text.clone())
        .flex_1()
        .min_w_0()
        .items_start()
        .gap(px(5.0))
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(color)
        .children(glyph.map(|glyph| div().flex_shrink_0().pt(px(2.0)).child(glyph.icon(13.0))))
        .child(div().flex_1().min_w_0().whitespace_normal().child(text))
}

/// The Check now button, what the last check found and the way to a newer release.
fn check_block(view: &MainWindow, cx: &mut Context<MainWindow>) -> gpui_kit::Div {
    let source = update_source(cx);
    let configured = source.key.as_ref().map(Option::is_some);
    let status = &view.settings.update;
    let (glyph, color, text) = update_line(status, &configured, cx);
    let disabled = !matches!(configured, Ok(true)) || *status == UpdateStatus::Checking;
    let check = Button::new("settings-check-now")
        .outline()
        .label("Check now")
        .disabled(disabled)
        .on_click(cx.listener(|this, _, _, cx| this.check_for_updates(cx)));
    let line = h_flex()
        .w_full()
        .items_center()
        .gap(px(10.0))
        .child(check)
        .child(update_message(glyph, color, text));
    let block = v_flex().w_full().items_start().gap(px(8.0)).child(line);
    if !matches!(status, UpdateStatus::Available(_)) {
        return block;
    }
    block.child(
        Button::new("settings-open-releases")
            .primary()
            .label("Open releases page")
            .on_click(|_, _, cx| cx.open_url(RELEASES_URL)),
    )
}

impl MainWindow {
    /// Counts the workspace's runs for the Data section, off the interface thread.
    pub(crate) fn load_stored_data(&mut self, cx: &mut Context<Self>) {
        self.settings.data = DataView::default();
        let Some(session) = self.open_mission_session() else {
            self.settings.data.runs = Some(Err("Open a mission to see its runs.".to_owned()));
            return;
        };
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let count = bg
                .spawn(async move { session.run_folder_count().map_err(|err| err.to_string()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.settings.data.runs = Some(count);
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
#[path = "settings_data_tests.rs"]
mod tests;
