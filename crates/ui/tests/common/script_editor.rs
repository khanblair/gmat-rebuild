//! Window harness for the script editor tests. Commands run from the keyboard.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, FocusHandle, IntoElement, Render,
    Subscription, TestAppContext, VisualTestContext, Window, base::Root, px, size,
};
use ui::components::{
    ScriptBarControl, ScriptCommand, ScriptEditor, ScriptEditorEvent, ScriptSyncState,
};

use super::{focus_on, press, settle, setup};

pub type Events = Rc<RefCell<Vec<ScriptEditorEvent>>>;

struct Harness {
    editor: Entity<ScriptEditor>,
    _sub: Subscription,
}

impl Harness {
    fn new(editor: Entity<ScriptEditor>, events: Events, cx: &mut Context<Self>) -> Self {
        let sub = cx.subscribe(&editor, move |_, _, event: &ScriptEditorEvent, _| {
            events.borrow_mut().push(*event);
        });
        Self { editor, _sub: sub }
    }
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.editor.clone()
    }
}

/// Opens a script editor in a window and returns it with its event log.
pub fn open_editor(
    cx: &mut TestAppContext,
) -> (Entity<ScriptEditor>, Events, &mut VisualTestContext) {
    setup(cx);
    let events: Events = Rc::default();
    let mut slot: Option<Entity<ScriptEditor>> = None;
    let (_, visual) = cx.add_window_view(|window, cx| {
        let editor = cx.new(|cx| ScriptEditor::new(window, cx));
        slot = Some(editor.clone());
        let harness = cx.new(|cx| Harness::new(editor, events.clone(), cx));
        Root::new(harness, window, cx)
    });
    visual.simulate_resize(size(px(960.0), px(640.0)));
    settle(visual);
    (slot.expect("editor created"), events, visual)
}

pub fn text_of(cx: &mut VisualTestContext, editor: &Entity<ScriptEditor>) -> String {
    cx.update(|_, app| editor.read(app).text(app).to_string())
}

pub fn status_of(cx: &mut VisualTestContext, editor: &Entity<ScriptEditor>) -> String {
    cx.update(|_, app| editor.read(app).status().to_string())
}

pub fn set_text(cx: &mut VisualTestContext, editor: &Entity<ScriptEditor>, text: &str) {
    cx.update(|window, app| editor.update(app, |e, cx| e.set_text(text, window, cx)));
    settle(cx);
}

pub fn set_sync(cx: &mut VisualTestContext, editor: &Entity<ScriptEditor>, sync: ScriptSyncState) {
    cx.update(|window, app| editor.update(app, |e, cx| e.set_sync_state(sync, window, cx)));
    settle(cx);
}

pub fn focus_editor(cx: &mut VisualTestContext, editor: &Entity<ScriptEditor>) {
    cx.update(|window, app| editor.update(app, |e, cx| e.focus_editor(window, cx)));
    settle(cx);
}

pub fn command_handle(
    cx: &mut VisualTestContext,
    editor: &Entity<ScriptEditor>,
    command: ScriptCommand,
) -> FocusHandle {
    cx.update(|_, app| {
        editor
            .read(app)
            .command_focus(command)
            .expect("toolbar control exists")
            .clone()
    })
}

pub fn bar_handle(
    cx: &mut VisualTestContext,
    editor: &Entity<ScriptEditor>,
    control: ScriptBarControl,
) -> FocusHandle {
    cx.update(|_, app| {
        editor
            .read(app)
            .bar_focus(control)
            .expect("bar control exists")
            .clone()
    })
}

/// Focuses a toolbar control and presses Enter on it.
pub fn run_from_toolbar(
    cx: &mut VisualTestContext,
    editor: &Entity<ScriptEditor>,
    command: ScriptCommand,
) {
    let handle = command_handle(cx, editor, command);
    focus_on(cx, &handle);
    press(cx, "enter");
}

/// Focuses a bar control and presses Enter on it.
pub fn press_bar(
    cx: &mut VisualTestContext,
    editor: &Entity<ScriptEditor>,
    control: ScriptBarControl,
) {
    let handle = bar_handle(cx, editor, control);
    focus_on(cx, &handle);
    press(cx, "enter");
}

pub fn write_clipboard(cx: &mut VisualTestContext, text: &str) {
    cx.update(|_, app| app.write_to_clipboard(ClipboardItem::new_string(text.to_owned())));
    settle(cx);
}
