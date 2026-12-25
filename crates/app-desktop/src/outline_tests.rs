//! Window tests for the sidebar outline: every open section has height at 960 x 640, Files starts
//! folded and its header opens it, and the command panel shows only while a command is selected.

use std::{fs, sync::Arc};

use gpui_kit::{
    Entity, Modifiers, ScrollDelta, TestAppContext, VisualTestContext, point, px, size,
    test::TestWindowExt as _,
};

use ui::components::AddPlace;

use crate::{
    panels::outline::Section,
    run_test_support::{
        FakePlan, LiveEnv, ScriptedLauncher, open_window, press_key, pump_until, settle,
    },
    shell::MainWindow,
};

const MISSION: &str = "Create Spacecraft Sat;\nCreate Propagator Prop;\nBeginMissionSequence;\nPropagate P1(Sat) {Sat.ElapsedSecs = 60};\nPropagate P2(Sat) {Sat.ElapsedSecs = 120};\n";

fn open<'a>(
    cx: &'a mut TestAppContext,
    env: &LiveEnv,
) -> (Entity<MainWindow>, &'a mut VisualTestContext) {
    fs::write(&env.mission_a, MISSION).expect("mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), Arc::clone(&launcher)));
    pump_until(cx, &shell, |view| {
        view.mission_book.listing.commands.len() == 2
    });
    cx.simulate_resize(size(px(960.0), px(640.0)));
    settle(cx);
    // At 960 px the window is compact. The outline stays docked there.
    (shell, cx)
}

fn height(cx: &mut VisualTestContext, id: &'static str) -> f32 {
    cx.update(|window, _| f32::from(window.find(id).bounds().size.height))
}

fn click_center(cx: &mut VisualTestContext, id: &'static str) {
    let center = cx.update(|window, _| window.find(id).bounds().center());
    cx.simulate_click(center, Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn open_sections_and_a_command_row_have_height_at_960_by_640(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-heights");
    let (_shell, cx) = open(cx, &env);
    for id in ["resources-section", "mission-section", "output-section"] {
        assert!(height(cx, id) > 0.0, "{id} has no height");
    }
    assert!(
        height(cx, "mission-row-0") > 0.0,
        "first command row has no height"
    );
}

#[gpui_kit::test]
fn files_starts_folded_and_its_header_opens_it(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-files");
    let (_shell, cx) = open(cx, &env);
    cx.update(|window, _| {
        assert!(window.try_find("workspace-files-list").is_none());
    });
    click_center(cx, "files-section-toggle");
    assert!(
        height(cx, "workspace-files-list") > 0.0,
        "Files did not open"
    );
}

#[gpui_kit::test]
fn command_panel_shows_only_after_a_command_is_selected(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-command-panel");
    let (_shell, cx) = open(cx, &env);
    cx.update(|window, _| {
        assert!(window.try_find("command-panel").is_none());
    });
    click_center(cx, "mission-row-0");
    cx.update(|window, _| {
        assert!(window.try_find("command-panel").is_some());
    });
}

#[gpui_kit::test]
fn return_and_space_on_a_focused_header_fold_and_unfold_its_section(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-keys");
    let (shell, cx) = open(cx, &env);
    let header = cx.update(|_, cx| {
        shell
            .read(cx)
            .part_focus
            .outline
            .header_focus(Section::Files)
            .clone()
    });
    cx.update(|window, cx| header.focus(window, cx));
    settle(cx);
    press_key(cx, "enter");
    assert!(
        height(cx, "workspace-files-list") > 0.0,
        "Return did not open Files"
    );
    press_key(cx, "space");
    cx.update(|window, _| {
        assert!(
            window.try_find("workspace-files-list").is_none(),
            "Space did not fold Files"
        );
    });
}

#[gpui_kit::test]
fn four_open_sections_scroll_instead_of_clipping(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-scroll");
    let (_shell, cx) = open(cx, &env);
    click_center(cx, "files-section-toggle");
    cx.update(|window, app| {
        let down = ScrollDelta::Pixels(point(px(0.0), px(-2000.0)));
        window.scroll("outline-scroll", down, app);
    });
    settle(cx);
    let bottom = cx.update(|window, _| window.find("files-section").bounds().bottom());
    assert!(bottom <= px(640.0), "Files stays out of reach: {bottom:?}");
}

#[gpui_kit::test]
fn return_on_a_header_button_does_not_fold_the_section(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-header-button");
    let (shell, cx) = open(cx, &env);
    let header = cx.update(|_, cx| {
        shell
            .read(cx)
            .part_focus
            .outline
            .header_focus(Section::Files)
            .clone()
    });
    cx.update(|window, cx| header.focus(window, cx));
    settle(cx);
    press_key(cx, "enter");
    press_key(cx, "tab");
    cx.update(|window, _| {
        assert!(!header.is_focused(window), "Tab did not leave the header");
    });
    press_key(cx, "enter");
    cx.update(|window, _| {
        assert!(
            window.try_find("workspace-files-list").is_some(),
            "Return on the folder button folded Files"
        );
    });
}

#[gpui_kit::test]
fn plus_buttons_sit_in_the_resources_and_mission_headers(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-header-add");
    let (_shell, cx) = open(cx, &env);
    cx.update(|window, _| {
        assert!(
            window
                .within("resources-section-header")
                .try_find("resource-tree-header-add")
                .is_some(),
            "the Resources header has no add button"
        );
        assert!(
            window
                .within("mission-section-header")
                .try_find("mission-tree-header-append")
                .is_some(),
            "the Mission sequence header has no add button"
        );
    });
}

#[gpui_kit::test]
fn the_add_list_of_a_short_mission_section_is_not_clipped(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-add-list");
    let (shell, cx) = open(cx, &env);
    let tree = cx.update(|_, cx| shell.read(cx).mission_book.tree.clone());
    cx.update(|_, cx| {
        tree.update(cx, |tree, cx| tree.open_add(AddPlace::Append, cx));
    });
    settle(cx);
    let (cancel, section) = cx.update(|window, _| {
        (
            window.find("mission-tree-add-cancel").bounds().bottom(),
            window.find("mission-section").bounds().bottom(),
        )
    });
    assert!(
        cancel <= section,
        "Cancel is cut off: {cancel:?} > {section:?}"
    );
    assert!(
        cancel <= px(640.0),
        "Cancel is below the window: {cancel:?}"
    );
    assert!(
        height(cx, "mission-tree-add-list") >= 48.0,
        "the type list has no room for two rows"
    );
}

fn sidebar_query(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) -> String {
    cx.update(|_, cx| shell.read(cx).part_focus.outline.query().to_owned())
}

fn focus_sidebar_search(cx: &mut VisualTestContext, shell: &Entity<MainWindow>) {
    let search = cx.update(|_, cx| shell.read(cx).part_focus.outline.search_focus(cx));
    cx.update(|window, cx| search.focus(window, cx));
    settle(cx);
}

#[gpui_kit::test]
fn typing_in_the_sidebar_box_filters_every_section_and_escape_clears(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-search");
    let (shell, cx) = open(cx, &env);
    focus_sidebar_search(cx, &shell);
    cx.simulate_input("Propagate");
    settle(cx);
    assert_eq!(sidebar_query(cx, &shell), "Propagate");
    let (resources, commands, output) = cx.update(|_, cx| {
        let view = shell.read(cx);
        (
            view.resource_book.tree.read(cx).query().to_owned(),
            view.mission_book.tree.read(cx).query().to_owned(),
            view.output_tree().read(cx).query().to_owned(),
        )
    });
    assert_eq!(resources, "Propagate", "resources did not get the search");
    assert_eq!(
        commands, "Propagate",
        "mission commands did not get the search"
    );
    assert_eq!(output, "Propagate", "outputs did not get the search");
    let files = cx
        .update(|_, cx| crate::panels::workspace_files_panel::matching_file_count(shell.read(cx)));
    assert_eq!(files, 0, "a file path without the search text still shows");
    press_key(cx, "escape");
    settle(cx);
    assert_eq!(
        sidebar_query(cx, &shell),
        "",
        "Escape did not clear the search"
    );
    let commands = cx.update(|_, cx| shell.read(cx).mission_book.tree.read(cx).query().to_owned());
    assert_eq!(commands, "", "Escape did not clear the mission commands");
}

#[gpui_kit::test]
fn sidebar_draws_no_tree_search_or_filter_row(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-no-tree-controls");
    let (shell, cx) = open(cx, &env);
    cx.update(|window, cx| {
        assert!(
            window.try_find("outline-search").is_some(),
            "the sidebar has no search box"
        );
        assert!(
            window.try_find("mission-tree-filter-all").is_none(),
            "the category filter row is still drawn in the sidebar"
        );
        let view = shell.read(cx);
        assert!(!view.resource_book.tree.read(cx).search_box_shown());
        assert!(!view.mission_book.tree.read(cx).controls_shown());
    });
}

#[gpui_kit::test]
fn down_from_the_sidebar_box_moves_into_the_first_section_with_a_match(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-search-down");
    let (shell, cx) = open(cx, &env);
    focus_sidebar_search(cx, &shell);
    cx.simulate_input("Propagate");
    settle(cx);
    press_key(cx, "down");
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
    cx.update(|window, _| {
        assert!(
            mission.is_focused(window),
            "Down did not move into the Mission section, the first one with a match"
        );
    });
}

#[gpui_kit::test]
fn mission_header_filter_menu_sets_and_clears_the_category_filter(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-filter-menu");
    let (shell, cx) = open(cx, &env);
    let tree = cx.update(|_, cx| shell.read(cx).mission_book.tree.clone());
    let filter =
        |cx: &mut VisualTestContext| cx.update(|_, cx| tree.read(cx).filter().map(str::to_owned));
    assert_eq!(filter(cx), None);
    click_center(cx, "mission-tree-header-filter");
    // Down moves onto the first category, after All; Return chooses it.
    press_key(cx, "down");
    press_key(cx, "down");
    press_key(cx, "enter");
    settle(cx);
    assert!(filter(cx).is_some(), "the menu did not set a category");
    click_center(cx, "mission-tree-header-filter");
    // Down moves onto All, the first item; Return clears the filter.
    press_key(cx, "down");
    press_key(cx, "enter");
    settle(cx);
    assert_eq!(filter(cx), None, "All did not clear the category filter");
}

#[gpui_kit::test]
fn a_search_opens_a_folded_section_that_holds_a_match(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-search-folded");
    let (shell, cx) = open(cx, &env);
    let folded = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.try_find("workspace-files-list").is_none())
    };
    assert!(folded(cx), "Files starts folded");
    let name = env.mission_a.file_name().expect("a file name");
    focus_sidebar_search(cx, &shell);
    cx.simulate_input(&name.to_string_lossy());
    settle(cx);
    assert!(!folded(cx), "the matching file stays hidden");
    press_key(cx, "escape");
    settle(cx);
    assert!(folded(cx), "clearing the search did not fold Files again");
}

#[gpui_kit::test]
fn the_command_panel_is_capped_closes_and_opens_again(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-command-close");
    let (_shell, cx) = open(cx, &env);
    click_center(cx, "mission-row-1");

    assert!(
        height(cx, "command-panel") <= height(cx, "left-panel") * 0.4,
        "the command panel takes more than its share"
    );
    assert!(
        height(cx, "mission-row-1") > 0.0,
        "the selected row is shown"
    );
    cx.update(|window, _| {
        let view = window.find("outline-scroll").bounds();
        let row = window.find("mission-row-1").bounds();
        assert!(
            row.top() >= view.top() && row.bottom() <= view.bottom(),
            "the selected row is out of view: {row:?} in {view:?}"
        );
    });

    click_center(cx, "command-close");
    cx.update(|window, _| {
        assert!(window.try_find("command-panel").is_none());
    });

    click_center(cx, "mission-row-1");
    cx.update(|window, _| {
        assert!(window.try_find("command-panel").is_some());
    });
}

#[gpui_kit::test]
fn a_compact_window_keeps_the_outline_beside_the_agent_panel(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-compact-agent");
    let (shell, cx) = open(cx, &env);
    cx.update(|window, cx| shell.update(cx, |this, cx| this.toggle_agent_panel(window, cx)));
    settle(cx);

    cx.update(|window, app| {
        let outline = window.find("left-panel").bounds();
        let agent = window.find("agent-panel").bounds();
        assert!(
            agent.left() >= outline.right(),
            "the agent panel covers the outline: {agent:?} over {outline:?}"
        );
        let view = shell.read(app);
        assert!(view.left_panel_open() && view.agent_panel_open());
    });
    // The outline still answers while the agent panel is open.
    click_center(cx, "mission-row-0");
    cx.update(|window, _| {
        assert!(window.try_find("command-panel").is_some());
    });
}

#[gpui_kit::test]
fn a_row_low_in_the_outline_stays_in_view_when_its_panel_opens(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-command-reveal");
    let commands: String = (1..=30)
        .map(|n| format!("Propagate P{n}(Sat) {{Sat.ElapsedSecs = 60}};\n"))
        .collect();
    let mission = format!(
        "Create Spacecraft Sat;\nCreate Propagator Prop;\nBeginMissionSequence;\n{commands}"
    );
    fs::write(&env.mission_a, mission).expect("mission");
    let launcher = ScriptedLauncher::new(FakePlan::Complete);
    let (shell, cx) = open_window(cx, env.config(env.mission_a.clone(), launcher));
    pump_until(cx, &shell, |view| {
        view.mission_book.listing.commands.len() == 30
    });
    settle(cx);

    // The lowest command row that shows whole before the panel opens.
    let low = cx.update(|window, _| {
        let view = window.find("outline-scroll").bounds();
        (0..30)
            .map(|n| format!("mission-row-{n}"))
            .filter_map(|id| window.try_find(id.clone()).map(|row| (id, row.bounds())))
            .rfind(|(_, row)| row.bottom() <= view.bottom())
            .expect("a command row in view")
    });
    cx.simulate_click(low.1.center(), Modifiers::default());
    settle(cx);
    settle(cx);

    cx.update(|window, _| {
        assert!(window.try_find("command-panel").is_some());
        let view = window.find("outline-scroll").bounds();
        let row = window.find(low.0.clone()).bounds();
        assert!(
            row.top() >= view.top() && row.bottom() <= view.bottom(),
            "the selected row {} is out of view: {row:?} in {view:?}",
            low.0
        );
    });
}

/// The command panel starts at about four tenths of the sidebar, and the divider above it can be
/// dragged.
#[gpui_kit::test]
fn the_command_panel_starts_near_four_tenths_and_its_divider_drags(cx: &mut TestAppContext) {
    let env = LiveEnv::new("outline-splitter");
    let (_shell, cx) = open(cx, &env);
    cx.simulate_resize(size(px(1440.0), px(857.0)));
    settle(cx);
    click_center(cx, "mission-row-0");
    settle(cx);

    let sidebar = height(cx, "left-panel");
    let before = height(cx, "command-panel");
    let share = before / sidebar;
    assert!((0.3..0.45).contains(&share), "share {share}");

    let top = cx.update(|window, _| window.find("command-panel").bounds().origin);
    let grab = point(top.x + px(20.0), top.y - px(1.0));
    let to = point(grab.x, grab.y - px(80.0));
    cx.simulate_mouse_down(grab, gpui_kit::MouseButton::Left, Modifiers::default());
    settle(cx);
    let held = Some(gpui_kit::MouseButton::Left);
    cx.simulate_mouse_move(point(grab.x, grab.y - px(10.0)), held, Modifiers::default());
    settle(cx);
    cx.simulate_mouse_move(to, held, Modifiers::default());
    settle(cx);
    cx.simulate_mouse_up(to, gpui_kit::MouseButton::Left, Modifiers::default());
    settle(cx);

    let after = height(cx, "command-panel");
    assert!(after > before + 40.0, "{before} -> {after}");
}
