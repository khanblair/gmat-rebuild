//! Headless window tests for the help overlay: the toolbar button, F1, search, a page and Back.
//! Each test writes its own small help folder in the temp directory and removes it at the end.

use std::{fs, path::PathBuf};

use app_core::{HelpBlock, HelpPage};
use gpui_kit::{
    AppContext as _, Entity, FocusHandle, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers,
    TestAppContext, VisualTestContext, base::Root, px, size, test::TestWindowExt as _,
};
use ui::components::{HelpView, MissionCommand};

use crate::help_wiring::panel_page_view;
use crate::{actions, shell::MainWindow};

/// The ids the Open help buttons had. None of them may be drawn in the main window.
pub(crate) const REMOVED_HELP_BUTTON_IDS: [&str; 11] = [
    "tb-help",
    "mission-help",
    "resources-help",
    "output-help",
    "work-area-help",
    "script-help",
    "plot-help",
    "messages-help",
    "agent-help",
    "resource-help",
    "command-help",
];

const INDEX_HTML: &str = "<html><head><title>Index</title></head><body>\
<h1>Help index</h1><p>Start here.</p></body></html>";

const ACHIEVE_HTML: &str = "<html><head><title>Achieve</title></head><body>\
<h1>Achieve</h1><p>The Achieve command targets a value.</p>\
<pre>Achieve.Element1 = 5</pre></body></html>";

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
    visual_cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(visual_cx);
    (shell.expect("main window created"), visual_cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

fn press_key(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).expect("valid keystroke");
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    settle(cx);
}

fn click(cx: &mut VisualTestContext, id: &'static str) {
    let center = cx.update(|window, _| window.find(id).bounds().center());
    cx.simulate_click(center, Modifiers::default());
    settle(cx);
}

/// Whether the overlay is open, and the view it shows.
fn help_state(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> (bool, HelpView) {
    cx.update(|_, cx| {
        let shell = shell.read(cx);
        (shell.help.open, shell.help.panel.read(cx).view().clone())
    })
}

/// Writes a help folder with an index page, an Achieve page and the two panel pages, and returns
/// its path.
fn help_folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gmat-help-window-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp help folder");
    fs::write(dir.join("index.html"), INDEX_HTML).expect("write index page");
    fs::write(dir.join("Achieve.html"), ACHIEVE_HTML).expect("write Achieve page");
    fs::write(dir.join("MissionTree.html"), page_html("MissionTree")).expect("write page");
    fs::write(dir.join("ResourceTree.html"), page_html("ResourceTree")).expect("write page");
    dir
}

/// A small help page with the given title.
fn page_html(title: &str) -> String {
    format!(
        "<html><head><title>{title}</title></head><body><h1>{title}</h1><p>Panel help.</p></body></html>"
    )
}

/// The name of the page a help view shows, or None for any other view.
fn shown_page(view: &HelpView) -> Option<&str> {
    match view {
        HelpView::Page { name, .. } => Some(name.as_str()),
        _ => None,
    }
}

/// Moves the keyboard focus to `handle`, as a click on that part would.
fn focus_part(cx: &mut VisualTestContext, handle: FocusHandle) {
    cx.update(|window, cx| handle.focus(window, cx));
    settle(cx);
}

#[gpui_kit::test]
fn mission_and_resource_search_fields_open_their_pages(cx: &mut TestAppContext) {
    let dir = help_folder("panel-search");
    let (shell, cx) = open_main_window(cx);
    let folder = dir.clone();
    cx.update(|_, cx| {
        shell.update(cx, |this, _| this.help.test_dir = Some(folder));
    });

    // The mission tree draws its list, the part that takes focus, only when it has a command.
    cx.update(|_, cx| {
        shell.update(cx, |this, cx| {
            this.mission_book.tree.update(cx, |tree, cx| {
                let command = MissionCommand::new("Propagate", "Prop", "Physics");
                tree.set_commands(vec![command], Vec::new(), cx);
            })
        })
    });
    settle(cx);
    let mission = cx.update(|_, cx| {
        shell
            .read(cx)
            .mission_book
            .tree
            .read(cx)
            .focus_handle()
            .clone()
    });
    focus_part(cx, mission);
    press_key(cx, "f1");
    let (open, view) = help_state(cx, &shell);
    assert!(open);
    assert_eq!(shown_page(&view), Some("MissionTree"));

    press_key(cx, "escape");
    let resource = cx.update(|_, cx| shell.read(cx).part_focus.outline.search_focus(cx));
    focus_part(cx, resource);
    press_key(cx, "f1");
    let (open, view) = help_state(cx, &shell);
    assert!(open);
    assert_eq!(shown_page(&view), Some("ResourceTree"));

    let _ = fs::remove_dir_all(&dir);
}

#[gpui_kit::test]
fn help_menu_opens_help_and_says_not_installed_without_engine(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    assert_eq!(help_state(cx, &shell), (false, HelpView::Empty));

    cx.dispatch_action(actions::OpenHelp);
    settle(cx);

    assert_eq!(help_state(cx, &shell), (true, HelpView::NotInstalled));
}

#[gpui_kit::test]
fn messages_panel_focus_then_f1_opens_help(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);
    assert_eq!(help_state(cx, &shell), (false, HelpView::Empty));

    cx.dispatch_action(actions::FocusMessagesPanel);
    settle(cx);
    press_key(cx, "f1");

    assert_eq!(help_state(cx, &shell), (true, HelpView::NotInstalled));
}

#[gpui_kit::test]
fn removed_help_buttons_are_not_drawn_in_the_main_window(cx: &mut TestAppContext) {
    let (_shell, cx) = open_main_window(cx);

    for id in REMOVED_HELP_BUTTON_IDS {
        assert!(
            cx.update(|window, _| window.try_find(id).is_none()),
            "the removed help button {id} is still drawn"
        );
    }
}

#[gpui_kit::test]
fn f1_opens_help(cx: &mut TestAppContext) {
    let (shell, cx) = open_main_window(cx);

    press_key(cx, "f1");

    assert!(help_state(cx, &shell).0);
}

#[gpui_kit::test]
fn search_lists_hits_and_opens_a_page_then_back_returns(cx: &mut TestAppContext) {
    let dir = help_folder("search");
    let (shell, cx) = open_main_window(cx);
    let folder = dir.clone();
    cx.update(|_, cx| {
        shell.update(cx, |this, _| this.help.test_dir = Some(folder));
    });

    press_key(cx, "f1");
    cx.simulate_input("targets value");
    settle(cx);
    press_key(cx, "enter");

    let (open, view) = help_state(cx, &shell);
    assert!(open);
    let HelpView::Results { hits, .. } = view else {
        panic!("expected search results");
    };
    assert!(hits.iter().any(|hit| hit.name == "Achieve"));

    click(cx, "help-hit-0");

    let (_, view) = help_state(cx, &shell);
    let HelpView::Page { name, blocks, .. } = view else {
        panic!("expected the Achieve page");
    };
    assert_eq!(name, "Achieve");
    assert!(!blocks.is_empty());

    click(cx, "help-back");

    assert!(matches!(help_state(cx, &shell).1, HelpView::Results { .. }));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_page_past_the_panel_cap_is_cut_and_says_so() {
    let blocks: Vec<HelpBlock> = (0..2001)
        .map(|n| HelpBlock::Paragraph(format!("block {n}")))
        .collect();
    let page = HelpPage {
        name: "Long".to_owned(),
        title: "Long".to_owned(),
        blocks,
    };
    let HelpView::Page { blocks, cut, .. } = panel_page_view(page) else {
        panic!("expected a page view");
    };
    assert_eq!(blocks.len(), 2000);
    assert!(cut);
}

#[test]
fn a_short_page_is_not_cut() {
    let page = HelpPage {
        name: "Short".to_owned(),
        title: "Short".to_owned(),
        blocks: vec![HelpBlock::Paragraph("one".to_owned())],
    };
    let HelpView::Page { blocks, cut, .. } = panel_page_view(page) else {
        panic!("expected a page view");
    };
    assert_eq!(blocks.len(), 1);
    assert!(!cut);
}
