//! Layout window test for the script editor: drawn alone in a 1000 x 700 window, the text
//! area is at least 350 px high, so the editor fills its pane.

mod common;

use common::*;
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, Render, TestAppContext, Window, base::Root, px,
    size,
};
use ui::components::ScriptEditor;

struct Alone(Entity<ScriptEditor>);

impl Render for Alone {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}

#[gpui_kit::test]
fn editor_text_area_fills_the_window_height(cx: &mut TestAppContext) {
    setup(cx);
    let mut slot: Option<Entity<ScriptEditor>> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let editor = cx.new(|cx| ScriptEditor::new(window, cx));
        slot = Some(editor.clone());
        let alone = cx.new(|_| Alone(editor));
        Root::new(alone, window, cx)
    });
    visual.simulate_resize(size(px(1000.0), px(700.0)));
    settle(visual);

    let editor = slot.expect("editor created");
    let height = visual.update(|_, app| editor.read(app).text_area_bounds(app).size.height);
    assert!(
        height >= px(350.0),
        "text area is {height:?} high, expected at least 350 px"
    );
}
