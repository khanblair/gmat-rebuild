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
    // At 960 px the window is compact, where the side panels are overlays that start closed.
    cx.update(|window, cx| shell.update(cx, |this, cx| this.toggle_left_panel(window, cx)));
    settle(cx);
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
