//! Window test: the command panel sits in the narrow sidebar, so its values are under their
//! labels and use the full width.

mod common;

use common::*;
use gpui_kit::{TestAppContext, px, size, test::TestWindowExt as _};
use ui::components::CommandPanel;

#[gpui_kit::test]
fn values_use_the_full_width_of_a_narrow_sidebar(cx: &mut TestAppContext) {
    let (_panel, cx) = open_in_root(cx, |window, cx| {
        let mut panel = CommandPanel::new(window, cx);
        panel.set_command("Maneuver", "Maneuver 'burn' TOI(Sat);", cx);
        panel
    });
    cx.simulate_resize(size(px(280.0), px(600.0)));
    settle(cx);
    let width = cx.update(|window, _| window.find("command-field-0").bounds().size.width);
    assert!(width > px(200.0), "the value box is squeezed: {width:?}");
}
