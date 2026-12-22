//! Playback of a plot's epochs, shared by the orbit view and the ground track.
//!
//! The cursor is an epoch key from the model's timeline, not a row index. Each
//! object shows the rows whose key is at or before the cursor, so objects with
//! different row counts line up by epoch. New rows never move the cursor, because
//! it stores a key, not a position in the list. Plain rules with no GPUI types.

use std::time::Duration;

/// Playback speeds, in timeline steps per tick. The limits are a quarter and eight times.
pub const SPEEDS: [f64; 6] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0];
/// Index into `SPEEDS` for a new playback: 1x.
const DEFAULT_SPEED: usize = 2;
/// Time between two ticks while playing.
pub const TICK_INTERVAL: Duration = Duration::from_millis(50);

/// One request from a control or a shortcut key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlaybackAction {
    /// Play from the start when stopped or at the end; otherwise pause.
    PlayPause,
    /// Pause and return to the full track.
    Stop,
    /// Pause and move this many steps. Negative goes back. The move is clamped to the ends.
    Step(isize),
    /// Move to this share of the timeline, from 0 (first epoch) to 1 (last epoch).
    Seek(f64),
    Slower,
    Faster,
}

/// Where playback is, and how fast it moves.
#[derive(Debug, Clone, PartialEq)]
pub struct Playback {
    /// The epoch key shown. `None` means the full track.
    cursor: Option<f64>,
    playing: bool,
    /// Index into `SPEEDS`.
    speed: usize,
    /// Fractional steps owed at speeds below 1x, carried from tick to tick.
    carry: f64,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            cursor: None,
            playing: false,
            speed: DEFAULT_SPEED,
            carry: 0.0,
        }
    }
}

impl Playback {
    /// The epoch key shown, or `None` for the full track.
    pub fn cursor(&self) -> Option<f64> {
        self.cursor
    }

    /// True while the cursor moves on its own.
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// The speed in timeline steps per tick.
    pub fn speed(&self) -> f64 {
        SPEEDS[self.speed]
    }

    /// The speed as text, such as "0.5x" or "2x".
    pub fn speed_text(&self) -> String {
        format!("{}x", self.speed())
    }

    /// Applies a request. `timeline` holds the model's epoch keys in ascending order.
    pub fn apply(&mut self, action: PlaybackAction, timeline: &[f64]) {
        match action {
            PlaybackAction::PlayPause => {
                if self.playing {
                    self.pause();
                } else {
                    self.play(timeline);
                }
            }
            PlaybackAction::Stop => self.stop(),
            PlaybackAction::Step(delta) => self.step(timeline, delta),
            PlaybackAction::Seek(share) => self.seek(timeline, share),
            PlaybackAction::Slower => self.speed = self.speed.saturating_sub(1),
            PlaybackAction::Faster => self.speed = (self.speed + 1).min(SPEEDS.len() - 1),
        }
    }

    /// Starts playing. From the full track, or from the last epoch, it starts at the first.
    /// Nothing happens when the timeline is empty.
    pub fn play(&mut self, timeline: &[f64]) {
        let (Some(&first), Some(&last)) = (timeline.first(), timeline.last()) else {
            return;
        };
        let at_end = self.cursor.is_none_or(|cursor| cursor >= last);
        if at_end {
            self.cursor = Some(first);
        }
        self.playing = true;
        self.carry = 0.0;
    }

    /// Stops moving the cursor. It stays where it is.
    pub fn pause(&mut self) {
        self.playing = false;
        self.carry = 0.0;
    }

    /// Pauses and returns to the full track. The speed is kept.
    pub fn stop(&mut self) {
        *self = Self {
            speed: self.speed,
            ..Self::default()
        };
    }

    /// Pauses and moves `delta` steps. From the full track, a forward step goes to the
    /// first epoch and a backward step to the last.
    pub fn step(&mut self, timeline: &[f64], delta: isize) {
        self.pause();
        let Some(last) = timeline.len().checked_sub(1) else {
            return;
        };
        let base = match self.cursor {
            None if delta >= 0 => -1,
            None => last as isize + 1,
            Some(cursor) => index_at(timeline, cursor) as isize,
        };
        let index = (base + delta).clamp(0, last as isize) as usize;
        self.cursor = Some(timeline[index]);
    }

    /// Moves to a share of the timeline, keeping the playing or paused state.
    /// A share outside 0 to 1 is clamped; a share that is not finite counts as 0.
    pub fn seek(&mut self, timeline: &[f64], share: f64) {
        let Some(last) = timeline.len().checked_sub(1) else {
            return;
        };
        let share = if share.is_finite() {
            share.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let index = (share * last as f64).round() as usize;
        self.cursor = Some(timeline[index]);
    }

    /// Moves the cursor by the speed. Returns true while still playing.
    /// Playing stops at the last epoch of the timeline.
    pub fn tick(&mut self, timeline: &[f64]) -> bool {
        if !self.playing {
            return false;
        }
        let Some(last) = timeline.len().checked_sub(1) else {
            self.pause();
            return false;
        };
        let mut index = self.cursor.map_or(0, |cursor| index_at(timeline, cursor));
        self.carry += self.speed();
        while self.carry >= 1.0 && index < last {
            index += 1;
            self.carry -= 1.0;
        }
        self.cursor = Some(timeline[index]);
        if index >= last {
            self.pause();
        }
        self.playing
    }
}

/// Index of the last timeline key at or before `cursor`. Zero when none is.
fn index_at(timeline: &[f64], cursor: f64) -> usize {
    timeline
        .partition_point(|&key| key <= cursor)
        .saturating_sub(1)
}

/// True when a row with this key is shown at this cursor. With no cursor, every row is shown.
pub fn shows(cursor: Option<f64>, key: f64) -> bool {
    cursor.is_none_or(|cursor| key <= cursor)
}

/// The action for a shortcut key: p plays or pauses, s stops, , and . step, [ and ] change speed.
pub fn playback_key(key: &str) -> Option<PlaybackAction> {
    match key {
        "p" => Some(PlaybackAction::PlayPause),
        "s" => Some(PlaybackAction::Stop),
        "," => Some(PlaybackAction::Step(-1)),
        "." => Some(PlaybackAction::Step(1)),
        "[" => Some(PlaybackAction::Slower),
        "]" => Some(PlaybackAction::Faster),
        _ => None,
    }
}

/// The action for a key on the focused position control: arrows step, Page keys
/// jump ten steps, Home and End go to the ends.
pub fn position_key(key: &str) -> Option<PlaybackAction> {
    match key {
        "left" => Some(PlaybackAction::Step(-1)),
        "right" => Some(PlaybackAction::Step(1)),
        "pageup" => Some(PlaybackAction::Step(-10)),
        "pagedown" => Some(PlaybackAction::Step(10)),
        "home" => Some(PlaybackAction::Seek(0.0)),
        "end" => Some(PlaybackAction::Seek(1.0)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "playback_tests.rs"]
mod tests;
