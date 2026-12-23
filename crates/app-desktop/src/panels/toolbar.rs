//! Main window toolbar rendered inside GPUI Kit's `TitleBar` with run status.

use std::path::{Path, PathBuf};

use gpui_kit::{
    App, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, WeakEntity, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, TitleBar,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
        v_flex,
    },
    div, px,
};
use ui::{
    components::{
        RunStatus, RunToolbarAction, RunToolbarFocus, escape_visible_text, render_run_controls,
        render_run_detail_strip, render_run_status,
    },
    tokens::{CONTROL_HEIGHT, SPACE_2, SPACE_3, SPACE_5, TOOLBAR_HEIGHT, TYPE_DENSE_SIZE},
};

use crate::shell::MainWindow;

fn build_open_button(view: &MainWindow, cx: &mut Context<MainWindow>) -> Button {
    let has_runner = view.has_runner();
    let blocked = view.run_actions_blocked();
    let focus = view.open_focus().clone();
    icon_button("tb-open", LucideIcon::FolderOpen)
        .tooltip("Open a mission file (Cmd+O)")
        .accessibility_label("Open mission")
        .track_focus(&focus)
        .tab_stop(true)
        .disabled(blocked)
        .on_click(cx.listener(move |this, _, window, cx| {
            if blocked {
                return;
            }
            if has_runner {
                this.open_mission_dialog(window, cx);
            } else {
                this.set_notice("Open mission is not available yet.", cx);
            }
        }))
}

fn build_new_button(view: &MainWindow, cx: &mut Context<MainWindow>) -> Button {
    let blocked = view.run_actions_blocked();
    icon_button("tb-new", LucideIcon::FilePlus)
        .tooltip("Create a new mission (Cmd+N)")
        .accessibility_label("New mission")
        .disabled(blocked)
        .on_click(cx.listener(|this, _, window, cx| this.new_mission_dialog(window, cx)))
}

/// A square, borderless icon button at the control height. Its name and tooltip are set by the
/// caller, so every icon button says what it does.
fn icon_button(id: &'static str, icon: LucideIcon) -> Button {
    Button::new(id)
        .small()
        .ghost()
        .icon(icon)
        .w(px(CONTROL_HEIGHT))
        .h(px(CONTROL_HEIGHT))
}

/// The recent missions as menu items. The list is the one shown now: a file that has gone is
/// already left out. Each item opens its mission through the same gate as Open.
fn recent_menu(menu: PopupMenu, shown: &[PathBuf], shell: &WeakEntity<MainWindow>) -> PopupMenu {
    if shown.is_empty() {
        return menu.item(PopupMenuItem::new("No recent missions").disabled(true));
    }
    shown.iter().fold(menu, |menu, path| {
        let shell = shell.clone();
        let target = path.clone();
        let label = recent_label(path);
        menu.item(
            PopupMenuItem::new(label)
                .on_click(move |_, window, cx| open_recent(&shell, &target, window, cx)),
        )
    })
}

fn open_recent(shell: &WeakEntity<MainWindow>, target: &Path, window: &mut Window, cx: &mut App) {
    let Some(shell) = shell.upgrade() else {
        return;
    };
    shell.update(cx, |this, cx| {
        this.request_open_mission(target.to_path_buf(), window, cx)
    });
}

/// File name and folder name, so two missions with one name can be told apart.
fn recent_label(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("mission");
    let folder = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str());
    match folder {
        Some(folder) => escape_visible_text(&format!("{name} ({folder})")).text,
        None => escape_visible_text(name).text,
    }
}

fn build_recent_button(view: &MainWindow, cx: &mut Context<MainWindow>) -> impl IntoElement {
    let blocked = view.run_actions_blocked();
    let shown = view.recent_missions_shown();
    let shell = cx.entity().downgrade();
    Button::new("tb-recent")
        .small()
        .ghost()
        .icon(LucideIcon::ChevronDown)
        .w(px(SPACE_5))
        .h(px(CONTROL_HEIGHT))
        .tooltip("Open a recent mission")
        .accessibility_label("Recent missions")
        .disabled(blocked)
        .dropdown_menu(move |menu, _, _| recent_menu(menu, &shown, &shell))
}

fn build_save_button(view: &MainWindow, cx: &mut Context<MainWindow>) -> Button {
    let blocked = view.save_blocked_reason(cx);
    icon_button("tb-save", LucideIcon::Save)
        .tooltip(blocked.unwrap_or("Save the script (Cmd+S)"))
        .accessibility_label("Save")
        .disabled(blocked.is_some())
        .on_click(cx.listener(|this, _, window, cx| this.save_from_toolbar(window, cx)))
}

fn panel_toggle_button(
    id: &'static str,
    label: &'static str,
    icon: LucideIcon,
    active: bool,
) -> Button {
    icon_button(id, icon)
        .tooltip(label)
        .accessibility_label(label)
        .toggled(active)
}

/// The widest the mission name may grow before it truncates.
const MISSION_MAX_WIDTH: f32 = 320.0;

/// The mission name, with its folder name in brackets when there is a folder. Control and
/// direction characters stay escaped. Without a mission it says so.
pub(crate) fn mission_label(name: Option<&str>, folder: Option<&str>) -> String {
    match (name, folder) {
        (Some(name), Some(folder)) => escape_visible_text(&format!("{name} ({folder})")).text,
        (Some(name), None) => escape_visible_text(name).text,
        (None, _) => "No mission open".to_owned(),
    }
}

/// The name of the folder the open mission works in.
fn mission_folder(view: &MainWindow) -> Option<String> {
    let folder = view.mission_workspace()?;
    let name = folder.file_name()?.to_str()?;
    Some(name.to_owned())
}

/// Renders the title bar with mission actions, run controls, the mission name in the middle,
/// the run result, optional wrapped detail strip, and panel toggles.
pub fn render_toolbar(
    view: &MainWindow,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let has_runner = view.has_runner();
    let status = view.run_status().clone();
    let focus = view.run_toolbar_focus().clone();
    let theme = cx.theme().clone();
    let detail_strip = render_run_detail_strip(&status, &theme);
    let has_detail = detail_strip.is_some();

    let bar = TitleBar::new()
        .h(px(TOOLBAR_HEIGHT))
        .flex_shrink_0()
        .bg(theme.title_bar)
        .border_color(theme.title_bar_border)
        .child(
            h_flex()
                .w_full()
                .h_full()
                .min_w_0()
                .items_center()
                .gap(px(SPACE_3))
                .pr(px(SPACE_3))
                .child(render_left_actions(view, &status, &focus, has_runner, cx))
                .child(render_mission_name(view, cx))
                .child(render_right_controls(view, &status, cx)),
        );
    let bar = if has_detail { bar } else { bar.border_b_1() };

    v_flex()
        .id("run-toolbar")
        .test_support()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .child(bar)
        .children(detail_strip)
}

fn render_left_actions(
    view: &MainWindow,
    status: &RunStatus,
    focus: &RunToolbarFocus,
    has_runner: bool,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let handle = cx.entity().downgrade();
    let run_controls = render_run_controls(status, focus, move |action, cx| {
        let _ = handle.update(cx, |this, cx| {
            if !has_runner {
                this.set_notice(action.notice(), cx);
                return;
            }
            match action {
                RunToolbarAction::Run => this.run_from_toolbar(cx),
                RunToolbarAction::Stop => this.stop_run(cx),
                RunToolbarAction::Pause => this.pause_or_resume_run(true, cx),
                RunToolbarAction::Resume => this.pause_or_resume_run(false, cx),
            }
        });
    });
    let divider = div()
        .flex_shrink_0()
        .w(px(1.0))
        .h(px(SPACE_5))
        .bg(cx.theme().border);

    h_flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(px(SPACE_2))
        .child(build_new_button(view, cx))
        .child(
            h_flex()
                .flex_shrink_0()
                .items_center()
                .child(build_open_button(view, cx))
                .child(build_recent_button(view, cx)),
        )
        .child(build_save_button(view, cx))
        .child(divider)
        .child(run_controls)
}

/// The mission file name and folder, in the middle of the bar. It truncates before it can
/// reach a button.
fn render_mission_name(view: &MainWindow, cx: &mut Context<MainWindow>) -> impl IntoElement {
    let folder = mission_folder(view);
    let visible = mission_label(view.mission_name(), folder.as_deref());
    let spoken = mission_label(view.mission_name(), None);
    let theme = cx.theme();
    h_flex()
        .flex_shrink(1.0)
        .min_w_0()
        .max_w(px(MISSION_MAX_WIDTH))
        .justify_center()
        .child(
            div()
                .id("toolbar-mission-name")
                .test_support()
                .aria_label(spoken)
                .min_w_0()
                .truncate()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.foreground)
                .child(visible),
        )
}

/// The run result, then the three panel toggles at the far right.
fn render_right_controls(
    view: &MainWindow,
    status: &RunStatus,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let toggles = render_panel_toggles(view, cx);
    let theme = cx.theme();
    let status_view = render_run_status(status, theme);

    h_flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .justify_end()
        .gap(px(SPACE_3))
        .child(status_view)
        .child(toggles)
}

fn render_panel_toggles(
    view: &MainWindow,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement + use<> {
    h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(SPACE_2))
        .child(
            panel_toggle_button(
                "tb-toggle-left",
                "Toggle left panel (Cmd+B)",
                LucideIcon::PanelLeft,
                view.left_panel_open(),
            )
            .on_click(cx.listener(|this, _, window, cx| this.toggle_left_panel(window, cx))),
        )
        .child(
            panel_toggle_button(
                "tb-toggle-messages",
                "Toggle messages panel (Cmd+J)",
                LucideIcon::PanelBottom,
                view.messages_visible(),
            )
            .on_click(cx.listener(|this, _, window, cx| this.toggle_messages_panel(window, cx))),
        )
        .child(
            panel_toggle_button(
                "tb-toggle-agent",
                "Toggle agent panel (Cmd+Shift+A)",
                LucideIcon::PanelRight,
                view.agent_panel_open(),
            )
            .on_click(cx.listener(|this, _, window, cx| this.toggle_agent_panel(window, cx))),
        )
}
