//! Playback for the ground track: the bar, the shortcut keys, and the timer that moves
//! the cursor while the track plays.

use gpui_kit::{AnyElement, Context, KeyDownEvent, Window, component::Theme};

use crate::{
    ground_model::GroundTrackModel,
    ground_view::GroundTrackView,
    playback::{PlaybackAction, playback_key},
    playback_chrome::{PlaybackBar, playback_bar, spawn_ticker},
};

impl GroundTrackView {
    /// Applies a playback request, then starts or stops the timer to match.
    pub(crate) fn playback_action(&mut self, action: PlaybackAction, cx: &mut Context<Self>) {
        let Some(model) = self.state().model().cloned() else {
            return;
        };
        self.playback.apply(action, model.borrow().timeline());
        self.sync_ticks(cx);
        cx.notify();
    }

    /// Starts the timer while playing, and drops it when playing stops. Only one timer runs.
    pub(crate) fn sync_ticks(&mut self, cx: &mut Context<Self>) {
        if !self.playback.is_playing() {
            self.play_task = None;
            self.ticking = false;
        } else if !self.ticking {
            self.ticking = true;
            self.play_task = Some(spawn_ticker(cx, Self::tick_playback));
        }
    }

    /// One timer tick: moves the cursor. Returns false when playback has stopped.
    fn tick_playback(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(model) = self.state().model().cloned() else {
            self.ticking = false;
            return false;
        };
        let keep_going = self.playback.tick(model.borrow().timeline());
        if !keep_going {
            self.ticking = false;
        }
        cx.notify();
        keep_going
    }

    /// Plays the whole track again from its first epoch.
    pub(crate) fn replay(&mut self, cx: &mut Context<Self>) {
        self.playback_action(PlaybackAction::Stop, cx);
        self.playback_action(PlaybackAction::PlayPause, cx);
    }

    /// True while the playback row shows: while playing, and while the cursor is set.
    pub(crate) fn replaying(&self) -> bool {
        self.playback.is_playing() || self.playback.cursor().is_some()
    }

    /// Shortcut keys for playback. They work while a control in this view has focus.
    pub(crate) fn on_playback_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.keystroke.modifiers;
        if modifiers.platform || modifiers.control || modifiers.alt {
            return;
        }
        if let Some(action) = playback_key(event.keystroke.key.as_str()) {
            // Stop takes the row away, so focus in it moves to Replay.
            if action == PlaybackAction::Stop && self.playback_focus.is_focused(window) {
                self.replay_focus().focus(window, cx);
            }
            self.playback_action(action, cx);
        }
    }

    /// The epoch text for the bar: the epoch at the cursor, or the full track.
    pub(crate) fn epoch_text(&self, model: &GroundTrackModel) -> String {
        self.playback.cursor().map_or_else(
            || "Full track".to_owned(),
            |key| format!("Epoch {}", model.epoch_label(key)),
        )
    }

    /// The playback bar, showing `epoch`.
    pub(crate) fn playback_controls(
        &self,
        epoch: String,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bar = PlaybackBar {
            playing: self.playback.is_playing(),
            epoch,
            speed: self.playback.speed_text(),
            focus: &self.playback_focus,
            after_stop: self.replay_focus(),
        };
        playback_bar(bar, theme, cx, Self::playback_action)
    }
}
