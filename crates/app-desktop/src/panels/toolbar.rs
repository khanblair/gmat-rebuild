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
    tokens::{SPACE_2, SPACE_3, TOOLBAR_HEIGHT, TYPE_DENSE_SIZE},
};

use crate::shell::MainWindow;

fn build_open_button(view: &MainWindow, cx: &mut Context<MainWindow>) -> Button {
    let has_runner = view.has_runner();
    let blocked = view.run_actions_blocked();
    let focus = view.open_focus().clone();
    Button::new("tb-open")
        .small()
        .ghost()
        .icon(LucideIcon::FolderOpen)
        .label("Open")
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
    Button::new("tb-new")
        .small()
        .ghost()
        .icon(LucideIcon::FilePlus)
        .label("New")
        .tooltip("Create a new mission")
        .accessibility_label("New mission")
        .disabled(blocked)
        .on_click(cx.listener(|this, _, window, cx| this.new_mission_dialog(window, cx)))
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
        .icon(LucideIcon::FileClock)
        .label("Recent")
        .tooltip("Open a recent mission")
        .accessibility_label("Recent missions")
        .disabled(blocked)
        .dropdown_menu(move |menu, _, _| recent_menu(menu, &shown, &shell))
}

fn build_save_button(view: &MainWindow, cx: &mut Context<MainWindow>) -> Button {
    let blocked = view.save_blocked_reason(cx);
    Button::new("tb-save")
        .small()
        .ghost()
        .icon(LucideIcon::Save)
        .label("Save")
        .tooltip(blocked.unwrap_or("Save the script"))
        .accessibility_label("Save")
        .disabled(blocked.is_some())
        .on_click(cx.listener(|this, _, window, cx| this.save_from_toolbar(window, cx)))
}

fn build_help_button(cx: &mut Context<MainWindow>) -> Button {
    Button::new("tb-help")
        .small()
        .ghost()
        .label("Open help")
        .tooltip("Open help (F1)")
        .accessibility_label("Open help")
        .on_click(cx.listener(|this, _, window, cx| this.open_help_index(window, cx)))
}

fn panel_toggle_button(
    id: &'static str,
    label: &'static str,
    icon: LucideIcon,
    active: bool,
) -> Button {
    Button::new(id)
        .small()
        .ghost()
        .icon(icon)
        .tooltip(label)
        .accessibility_label(label)
        .toggled(active)
}

/// Renders the title bar with mission actions, run controls, status badge,
/// optional wrapped detail strip, and panel toggles.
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
                .justify_between()
                .gap(px(SPACE_3))
                .pr(px(SPACE_3))
                .child(render_left_actions(view, &status, &focus, has_runner, cx))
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

    h_flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(SPACE_2))
        .child(build_new_button(view, cx))
        .child(build_open_button(view, cx))
        .child(build_recent_button(view, cx))
        .child(build_save_button(view, cx))
        .child(build_help_button(cx))
        .child(run_controls)
}

fn render_right_controls(
    view: &MainWindow,
    status: &RunStatus,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let toggles = render_panel_toggles(view, cx);
    let theme = cx.theme();
    let display_mission = view
        .mission_name()
        .map(|name| escape_visible_text(name).text)
        .unwrap_or_else(|| "No mission open".to_owned());
    let mission_text = div()
        .id("toolbar-mission-name")
        .test_support()
        .aria_label(display_mission.clone())
        .min_w_0()
        .truncate()
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.foreground)
        .child(display_mission);
    let status_view = render_run_status(status, theme);

    h_flex()
        .min_w_0()
        .items_center()
        .gap(px(SPACE_3))
        .child(
            h_flex()
                .min_w_0()
                .items_center()
                .gap(px(SPACE_2))
                .child(mission_text)
                .child(status_view),
        )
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
