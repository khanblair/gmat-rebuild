//! The playback bar shared by the orbit view and the ground track: play or pause,
//! stop, step, slower and faster, and a position control that shows the epoch.
//! Also the timer that drives playback while it runs.

use gpui_kit::{
    AnyElement, ClickEvent, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, StatefulInteractiveElement as _, Styled, Task, TestSupportExt as _,
    component::{Theme, h_flex},
    div, px,
};
use ui::tokens::{CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_2, SPACE_3, TYPE_LABEL_SIZE};

use crate::playback::{PlaybackAction, TICK_INTERVAL, position_key};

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
}

/// The playback bar. Buttons and the position control send their request on click,
/// Enter or Space, and the position control also on the keys in `position_key`.
pub fn playback_bar<V: 'static>(
    bar: PlaybackBar,
    theme: &Theme,
    cx: &mut Context<V>,
    act: Handler<V>,
) -> AnyElement {
    let focus = bar.focus;
    let play_label = if bar.playing { "Pause" } else { "Play" };
    let buttons = [
        ButtonSpec {
            id: "playback-play",
            label: play_label,
            focus: &focus.play,
            action: PlaybackAction::PlayPause,
        },
        ButtonSpec {
            id: "playback-stop",
            label: "Stop",
            focus: &focus.stop,
            action: PlaybackAction::Stop,
        },
        ButtonSpec {
            id: "playback-back",
            label: "Step back",
            focus: &focus.back,
            action: PlaybackAction::Step(-1),
        },
        ButtonSpec {
            id: "playback-forward",
            label: "Step forward",
            focus: &focus.forward,
            action: PlaybackAction::Step(1),
        },
        ButtonSpec {
            id: "playback-slower",
            label: "Slower",
            focus: &focus.slower,
            action: PlaybackAction::Slower,
        },
        ButtonSpec {
            id: "playback-faster",
            label: "Faster",
            focus: &focus.faster,
            action: PlaybackAction::Faster,
        },
    ];
    h_flex()
        .gap(px(SPACE_2))
        .px(px(SPACE_3))
        .pt(px(SPACE_2))
        .flex_wrap()
        .flex_shrink_0()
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

/// A text button. Its request is sent on click, Enter or Space.
fn control<V: 'static>(
    spec: ButtonSpec,
    theme: &Theme,
    cx: &mut Context<V>,
    act: Handler<V>,
) -> AnyElement {
    let action = spec.action;
    div()
        .id(spec.id)
        .track_focus(spec.focus)
        .tab_stop(true)
        .test_support()
        .aria_label(spec.label)
        .h(px(CONTROL_HEIGHT))
        .px(px(SPACE_3))
        .flex()
        .items_center()
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border)
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.foreground)
        .child(spec.label)
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            act(this, action, cx);
        }))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                act(this, action, cx);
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
        .h(px(CONTROL_HEIGHT))
        .px(px(SPACE_3))
        .flex()
        .items_center()
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border)
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(theme.muted_foreground)
        .child(text)
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
            if let Some(action) = position_key(event.keystroke.key.as_str()) {
                act(this, action, cx);
            }
        }))
        .into_any_element()
}
