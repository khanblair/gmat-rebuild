//! The file name at the left of the header. It opens the menu with the file actions and the
//! Messages panel switch.

use std::path::{Path, PathBuf};

use gpui_kit::{
    App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _, WeakEntity, Window,
    component::{
        ActiveTheme as _, Sizable as _, Size,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
        v_flex,
    },
    div, px,
};
use ui::{components::escape_visible_text, kit::dot, tokens::RADIUS_CONTROL};

use crate::shell::MainWindow;

/// The height of the two-line file name button.
const NAME_HEIGHT: f32 = 36.0;
/// The widest the file name may grow before it truncates.
const NAME_MAX_WIDTH: f32 = 260.0;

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

/// What the menu offers, read when the header is drawn.
struct FileMenu {
    blocked: bool,
    save_blocked: bool,
    recent: Vec<PathBuf>,
    messages_shown: bool,
    shell: WeakEntity<MainWindow>,
}

/// The file name button and its menu.
pub(crate) fn file_menu_button(
    view: &MainWindow,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let menu = FileMenu {
        blocked: view.run_actions_blocked(),
        save_blocked: view.save_blocked_reason(cx).is_some(),
        recent: view.recent_missions_shown(),
        messages_shown: view.messages_visible(),
        shell: cx.entity().downgrade(),
    };
    Button::new("tb-file")
        .ghost()
        .with_size(Size::Large)
        .h(px(NAME_HEIGHT))
        .px(px(6.0))
        .rounded(px(RADIUS_CONTROL))
        .accessibility_label("File menu")
        .tooltip("New, open and save missions")
        .track_focus(view.open_focus())
        .tab_stop(true)
        .child(name_lines(view, cx))
        .dropdown_menu(move |popup, _, _| fill_menu(popup, &menu))
}

/// The file name with its unsaved mark, over the folder name and the app name.
fn name_lines(view: &MainWindow, cx: &Context<MainWindow>) -> impl IntoElement {
    let theme = cx.theme();
    let shown = mission_label(view.mission_name(), None);
    let spoken = shown.clone();
    let under = mission_folder(view).map_or_else(
        || "Periapsis".to_owned(),
        |folder| escape_visible_text(&format!("{folder}, Periapsis")).text,
    );
    let dirty = view.mission_pane.read(cx).is_dirty(cx);
    v_flex()
        .items_start()
        .min_w_0()
        .max_w(px(NAME_MAX_WIDTH))
        .line_height(px(16.0))
        .child(
            h_flex()
                .gap(px(6.0))
                .max_w_full()
                .min_w_0()
                .items_center()
                .child(
                    div()
                        .id("toolbar-mission-name")
                        .test_support()
                        .aria_label(spoken)
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child(shown),
                )
                .children(dirty.then(|| dot(theme.muted_foreground, 7.0))),
        )
        .child(
            div()
                .max_w_full()
                .truncate()
                .text_size(px(11.0))
                .text_color(theme.muted_foreground)
                .child(under),
        )
}

/// One menu entry that runs `run` on the window.
fn entry(
    label: &'static str,
    disabled: bool,
    shell: &WeakEntity<MainWindow>,
    run: fn(&mut MainWindow, &mut Window, &mut Context<MainWindow>),
) -> PopupMenuItem {
    let shell = shell.clone();
    PopupMenuItem::new(label)
        .disabled(disabled)
        .on_click(move |_, window, cx| {
            let _ = shell.update(cx, |this, cx| run(this, window, cx));
        })
}

fn open_mission(this: &mut MainWindow, window: &mut Window, cx: &mut Context<MainWindow>) {
    if this.has_runner() {
        this.open_mission_dialog(window, cx);
    } else {
        this.set_notice("Open mission is not available yet.", cx);
    }
}

fn fill_menu(popup: PopupMenu, menu: &FileMenu) -> PopupMenu {
    let shell = &menu.shell;
    let popup = popup
        .item(entry(
            "New mission (Cmd+N)",
            menu.blocked,
            shell,
            MainWindow::new_mission_dialog,
        ))
        .item(entry(
            "Open mission (Cmd+O)",
            menu.blocked,
            shell,
            open_mission,
        ))
        .item(entry(
            "Save (Cmd+S)",
            menu.save_blocked,
            shell,
            MainWindow::save_from_toolbar,
        ))
        .separator()
        .label("Recent missions");
    let messages = if menu.messages_shown {
        "Hide messages (Cmd+J)"
    } else {
        "Show messages (Cmd+J)"
    };
    recent_entries(popup, menu).separator().item(entry(
        messages,
        false,
        shell,
        MainWindow::toggle_messages_panel,
    ))
}

/// The recent missions as menu items. The list is the one shown now: a file that has gone is
/// already left out. Each item opens its mission through the same gate as Open.
fn recent_entries(popup: PopupMenu, menu: &FileMenu) -> PopupMenu {
    if menu.recent.is_empty() {
        return popup.item(PopupMenuItem::new("No recent missions").disabled(true));
    }
    menu.recent.iter().fold(popup, |popup, path| {
        let shell = menu.shell.clone();
        let target = path.clone();
        popup.item(
            PopupMenuItem::new(recent_label(path))
                .disabled(menu.blocked)
                .on_click(move |_, window, cx| open_recent(&shell, &target, window, cx)),
        )
    })
}

fn open_recent(shell: &WeakEntity<MainWindow>, target: &Path, window: &mut Window, cx: &mut App) {
    let _ = shell.update(cx, |this, cx| {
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
    mission_label(Some(name), folder)
}
