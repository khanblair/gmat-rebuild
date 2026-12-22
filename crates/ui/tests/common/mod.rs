//! Shared helpers for the keyboard window tests.
#![allow(dead_code)]

use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, Render, TestAppContext, VisualTestContext,
    Window, base::Root, px, size, test::TestWindowExt as _,
};

/// Tab presses allowed before a control counts as unreachable.
pub const MAX_TABS: usize = 60;

pub fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }
}

pub fn setup(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        ui::init_theme(cx).expect("embedded theme loads");
        cx.set_reduce_motion(true);
    });
}

pub fn focused(cx: &mut VisualTestContext) -> Option<FocusHandle> {
    cx.update(|window, app| window.focused(app))
}

/// Presses Tab until `target` has focus. Returns false if it never does.
pub fn tab_reaches(cx: &mut VisualTestContext, target: &FocusHandle) -> bool {
    for _ in 0..MAX_TABS {
        cx.simulate_keystrokes("tab");
        settle(cx);
        if focused(cx).as_ref() == Some(target) {
            return true;
        }
    }
    false
}

/// Focuses `target`, then checks that Shift+Tab leaves it (when `leaves` is true,
/// for a control with other Tab stops) and that Tab returns to it.
pub fn shift_tab_round_trip(cx: &mut VisualTestContext, target: &FocusHandle, leaves: bool) {
    cx.update(|window, app| target.focus(window, app));
    settle(cx);
    assert_eq!(
        focused(cx).as_ref(),
        Some(target),
        "focus set on the control"
    );

    cx.simulate_keystrokes("shift-tab");
    settle(cx);
    if leaves {
        assert_ne!(
            focused(cx).as_ref(),
            Some(target),
            "Shift+Tab leaves the control"
        );
    }

    cx.simulate_keystrokes("tab");
    settle(cx);
    assert_eq!(
        focused(cx).as_ref(),
        Some(target),
        "Tab returns to the control"
    );
}

pub fn press(cx: &mut VisualTestContext, key: &str) {
    cx.update(|window, app| window.press(key, app));
    settle(cx);
}

pub fn focus_on(cx: &mut VisualTestContext, target: &FocusHandle) {
    cx.update(|window, app| target.focus(window, app));
    settle(cx);
}

pub fn open_in_root<V: Render + 'static>(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V,
) -> (Entity<V>, &mut VisualTestContext) {
    setup(cx);
    let mut entity: Option<Entity<V>> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| build(window, cx));
        entity = Some(view.clone());
        Root::new(view, window, cx)
    });
    visual.simulate_resize(size(px(900.0), px(600.0)));
    settle(visual);
    (entity.expect("view created"), visual)
}

pub mod script_editor;
