//! The app's own question box: a dimmed window, a card with a title and one paragraph, and the
//! answers at the bottom right. Escape and a click on the dimmed window answer nothing. Return
//! does nothing by itself: it presses only the button that has the keyboard focus, and the
//! first button, which is the safe one, takes the focus when the box opens.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::{
    App, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement, Styled, Window,
    component::{
        ActiveTheme as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogFooter,
    },
    div, px,
};
use ui::kit::btn;

use crate::shell::MainWindow;

const WIDTH: f32 = 420.0;
const PADDING: f32 = 20.0;
const RADIUS: f32 = 14.0;
const TITLE_SIZE: f32 = 15.0;
const BODY_SIZE: f32 = 13.0;

/// One question. `choices` are listed left to right; the last is drawn as the main action.
#[derive(Clone)]
pub(crate) struct Question {
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) choices: &'static [&'static str],
}

/// The answer callback: the position of the pressed choice, or `None` for no choice.
type Answer = dyn Fn(&mut MainWindow, Option<usize>, &mut Window, &mut Context<MainWindow>);

/// Runs the answer once, whichever way the box closes.
#[derive(Clone)]
struct Reply {
    answered: Rc<Cell<bool>>,
    shell: gpui_kit::WeakEntity<MainWindow>,
    answer: Rc<Answer>,
}

impl Reply {
    fn send(&self, choice: Option<usize>, window: &mut Window, cx: &mut App) {
        if self.answered.replace(true) {
            return;
        }
        let shell = self.shell.clone();
        let answer = Rc::clone(&self.answer);
        // The box is still being drawn or closed, so the window answers after it.
        window.defer(cx, move |window, cx| {
            let _ = shell.update(cx, |this, cx| answer(this, choice, window, cx));
        });
    }
}

impl MainWindow {
    /// Opens the box. `answer` runs once.
    pub(crate) fn ask(
        &mut self,
        question: Question,
        window: &mut Window,
        cx: &mut Context<Self>,
        answer: impl Fn(&mut Self, Option<usize>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let reply = Reply {
            answered: Rc::new(Cell::new(false)),
            shell: cx.entity().downgrade(),
            answer: Rc::new(answer),
        };
        window.open_dialog(cx, move |dialog, _, cx| {
            let closed = reply.clone();
            dialog
                .w(px(WIDTH))
                .centered()
                .p(px(PADDING))
                .rounded(px(RADIUS))
                .close_button(false)
                .overlay_closable(false)
                .title(
                    div()
                        .text_size(px(TITLE_SIZE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(question.title.clone()),
                )
                .child(
                    div()
                        .id("confirm-body")
                        .text_size(px(BODY_SIZE))
                        .text_color(cx.theme().muted_foreground)
                        .child(question.body.clone()),
                )
                .footer(footer(question.choices, &reply))
                // Return reaches the box only when no button has the focus. It answers nothing.
                .on_ok(|_, _, _| false)
                .on_close(move |_, window, cx| closed.send(None, window, cx))
        });
    }
}

fn footer(choices: &'static [&'static str], reply: &Reply) -> impl IntoElement {
    let main = choices.len().saturating_sub(1);
    let buttons = choices.iter().enumerate().map(|(index, label)| {
        let reply = reply.clone();
        let button: Button = btn(format!("confirm-choice-{index}"), *label)
            .accessibility_label(*label)
            .tab_stop(true)
            .on_click(move |_, window, cx| {
                reply.send(Some(index), window, cx);
                window.close_dialog(cx);
            });
        if index == main {
            button.primary()
        } else {
            button.outline()
        }
    });
    DialogFooter::new()
        .justify_end()
        .gap(px(8.0))
        .children(buttons)
}
