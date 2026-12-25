//! The playback bar shared by the orbit view and the ground track: play or pause,
//! stop, step, slower and faster, and a position control that shows the epoch.
//! Also the timer that drives playback while it runs.

use gpui_kit::{
    AnyElement, ClickEvent, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, StatefulInteractiveElement as _, Styled, Task, TestSupportExt as _, Window,
    component::{Theme, h_flex},
    div, px,
};
use ui::tokens::{RADIUS_CONTROL, SPACE_2, SPACE_3, TYPE_DENSE_SIZE};

use crate::{
    playback::{PlaybackAction, TICK_INTERVAL, position_key},
    plot_bar::BAR_BUTTON_HEIGHT,
};

/// A view's handler for a playback request.
pub type Handler<V> = fn(&mut V, PlaybackAction, &mut Context<V>);

/// One focus handle per control, so each one is a tab stop in the view.
pub struct PlaybackFocus {
    pub play: FocusHandle,
    pub stop: FocusHandle,
    pub back: FocusHandle,
    pub forward: FocusHandle,
    pub slower: FocusHandle,
    pub faster: FocusHandle,
    pub position: FocusHandle,
}

impl PlaybackFocus {
    /// Builds the handles by calling `handle` once for each control, in tab order.
    pub fn new(mut handle: impl FnMut() -> FocusHandle) -> Self {
        Self {
            play: handle(),
            stop: handle(),
            back: handle(),
            forward: handle(),
            slower: handle(),
            faster: handle(),
            position: handle(),
        }
    }

    /// True while keyboard focus is on a control of the row.
    pub fn is_focused(&self, window: &Window) -> bool {
        [
            &self.play,
            &self.stop,
            &self.back,
            &self.forward,
            &self.slower,
            &self.faster,
            &self.position,
        ]
        .iter()
        .any(|handle| handle.is_focused(window))
    }
}

/// What the bar shows, and where its focus goes.
pub struct PlaybackBar<'a> {
    /// True while playing, so the play button reads "Pause".
    pub playing: bool,
    /// Text for the current epoch, or for the full track.
    pub epoch: String,
    /// Text for the speed, such as "2x".
    pub speed: String,
    pub focus: &'a PlaybackFocus,
    /// Where focus goes on Stop, which takes the row away.
    pub after_stop: &'a FocusHandle,
}

/// Starts the timer that ticks a view while it plays. Each tick calls `tick`, and the
/// timer ends when `tick` returns false or when the view has been dropped. Dropping
/// the returned task cancels the timer.
pub fn spawn_ticker<V: 'static>(
    cx: &mut Context<V>,
    tick: fn(&mut V, &mut Context<V>) -> bool,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(TICK_INTERVAL).await;
            match this.update(cx, tick) {
                Ok(true) => {}
                _ => break,
            }
        }
    })
}

/// One text button and the request it sends.
struct ButtonSpec<'a> {
    id: &'static str,
    label: &'static str,
    focus: &'a FocusHandle,
    action: PlaybackAction,
    /// The control that takes the focus after the click.
    then_focus: Option<FocusHandle>,
}

/// The row's buttons, in their order.
fn button_specs<'a>(bar: &PlaybackBar<'a>) -> [ButtonSpec<'a>; 6] {
    let focus = bar.focus;
    let play_label = if bar.playing { "Pause" } else { "Play" };
    [
        ButtonSpec {
            id: "playback-play",
            label: play_label,
            focus: &focus.play,
            action: PlaybackAction::PlayPause,
            then_focus: None,
        },
        ButtonSpec {
            id: "playback-stop",
            label: "Stop",
            focus: &focus.stop,
            action: PlaybackAction::Stop,
            then_focus: Some(bar.after_stop.clone()),
        },
        ButtonSpec {
            id: "playback-back",
            label: "Step back",
            focus: &focus.back,
            action: PlaybackAction::Step(-1),
            then_focus: None,
        },
        ButtonSpec {
            id: "playback-forward",
            label: "Step forward",
            focus: &focus.forward,
            action: PlaybackAction::Step(1),
            then_focus: None,
        },
        ButtonSpec {
            id: "playback-slower",
            label: "Slower",
            focus: &focus.slower,
            action: PlaybackAction::Slower,
            then_focus: None,
        },
        ButtonSpec {
            id: "playback-faster",
            label: "Faster",
            focus: &focus.faster,
            action: PlaybackAction::Faster,
            then_focus: None,
        },
    ]
}

/// The playback bar. Buttons send their request on click, which gpui also sends for
/// Enter and Space. The position control sends the keys in `position_key`.
pub fn playback_bar<V: 'static>(
    bar: PlaybackBar,
    theme: &Theme,
    cx: &mut Context<V>,
    act: Handler<V>,
) -> AnyElement {
    let buttons = button_specs(&bar);
    let focus = bar.focus;
    h_flex()
        .gap(px(SPACE_2))
        .pl(px(14.0))
        .pr(px(SPACE_3))
        .py(px(SPACE_2))
        .flex_wrap()
        .flex_shrink_0()
        .border_b_1()
        .border_color(theme.border)
        .children(
            buttons
                .into_iter()
                .map(|spec| control(spec, theme, cx, act)),
        )
        .child(position(
            format!("{} · {}", bar.epoch, bar.speed),
            &focus.position,
            theme,
            cx,
            act,
        ))
        .into_any_element()
}

/// A text button. Its request is sent on click. gpui also sends a click on Enter and
/// Space, so the button needs no key handler of its own (a second one would act twice).
fn control<V: 'static>(
    spec: ButtonSpec,
    theme: &Theme,
    cx: &mut Context<V>,
    act: Handler<V>,
) -> AnyElement {
    let action = spec.action;
    let then_focus = spec.then_focus;
    let (hover, ring) = (theme.muted, theme.ring);
    div()
        .id(spec.id)
        .track_focus(spec.focus)
        .tab_stop(true)
        .test_support()
        .aria_label(spec.label)
        .h(px(BAR_BUTTON_HEIGHT))
        .px(px(SPACE_3))
        .flex()
        .items_center()
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.input)
        .hover(move |style| style.bg(hover))
        .focus_visible(move |style| style.border_2().border_color(ring))
        .cursor_pointer()
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.foreground)
        .child(spec.label)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            act(this, action, cx);
            if let Some(focus) = &then_focus {
                focus.focus(window, cx);
            }
        }))
        .into_any_element()
}

/// The position control: it shows the epoch and takes the keys in `position_key`.
fn position<V: 'static>(
    text: String,
    focus: &FocusHandle,
    theme: &Theme,
    cx: &mut Context<V>,
    act: Handler<V>,
) -> AnyElement {
    div()
        .id("playback-position")
        .track_focus(focus)
        .tab_stop(true)
        .test_support()
        .aria_label("Playback position")
        .h(px(BAR_BUTTON_HEIGHT))
        .px(px(SPACE_3))
        .flex()
        .items_center()
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.input)
        .font_family(theme.mono_font_family.clone())
        .text_size(px(TYPE_DENSE_SIZE))
        .text_color(theme.muted_foreground)
        .child(text)
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
            if let Some(action) = position_key(event.keystroke.key.as_str()) {
                act(this, action, cx);
            }
        }))
        .into_any_element()
}
