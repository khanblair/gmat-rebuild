//! Frame time collection for `--bench`.
//!
//! What it measures: the wall-clock time between the starts of two consecutive
//! paint passes of the window. A paint pass runs when the macOS display link
//! asks for a frame. Its work, including taking the next Metal drawable (which
//! blocks when the GPU is behind) and submitting the frame, must finish before
//! the next pass can start. So a slow CPU or a slow GPU both show up as a
//! longer interval. It is the rate at which frames are handed to the display,
//! not the time light leaves the screen, and it does not split CPU from GPU
//! time. The time spent inside our own paint code is recorded as a second
//! series to show how much of the interval is ours.

use std::time::{Duration, Instant};

/// A frame interval longer than this missed a 60 Hz refresh.
pub const LATE_MS: f64 = 25.0;
/// Largest share of late frames that still passes.
pub const MAX_LATE_SHARE: f64 = 0.01;
/// Budget for our own paint code at the 99th percentile.
pub const PAINT_BUDGET_MS: f64 = 8.0;

/// Frames at the start of a run that are thrown away: window creation, glyph
/// and atlas warm-up, and display link start.
const WARMUP: Duration = Duration::from_secs(2);

pub struct Bench {
    duration: Duration,
    started: Option<Instant>,
    last_paint: Option<Instant>,
    intervals_ms: Vec<f64>,
    cpu_ms: Vec<f64>,
}

/// Percentiles of one series, in milliseconds.
#[derive(Clone, Copy)]
pub struct Stats {
    pub p50: f64,
    pub p99: f64,
    pub max: f64,
}

pub struct Summary {
    pub frames: usize,
    pub late: usize,
    pub interval: Stats,
    pub cpu: Stats,
}

impl Bench {
    pub fn new(seconds: u64) -> Self {
        Self {
            duration: Duration::from_secs(seconds),
            started: None,
            last_paint: None,
            intervals_ms: Vec::new(),
            cpu_ms: Vec::new(),
        }
    }

    /// Record one paint pass. `now` is when the pass started and `cpu` how long
    /// our paint code took. Returns true when the run is over.
    pub fn record(&mut self, now: Instant, cpu: Duration) -> bool {
        let started = *self.started.get_or_insert(now);
        let elapsed = now.duration_since(started);
        if elapsed >= WARMUP + self.duration {
            return true;
        }
        if elapsed >= WARMUP
            && let Some(last) = self.last_paint
        {
            self.intervals_ms
                .push(now.duration_since(last).as_secs_f64() * 1000.0);
            self.cpu_ms.push(cpu.as_secs_f64() * 1000.0);
        }
        self.last_paint = Some(now);
        false
    }

    /// Time since the first frame, used to drive a scripted camera.
    pub fn elapsed_secs(&self, now: Instant) -> f32 {
        self.started
            .map_or(0.0, |started| now.duration_since(started).as_secs_f32())
    }

    pub fn summary(&self) -> Option<Summary> {
        if self.intervals_ms.is_empty() {
            return None;
        }
        Some(Summary {
            frames: self.intervals_ms.len(),
            late: self.intervals_ms.iter().filter(|ms| **ms > LATE_MS).count(),
            interval: stats(&self.intervals_ms),
            cpu: stats(&self.cpu_ms),
        })
    }
}

/// Nearest-rank percentiles.
fn stats(values: &[f64]) -> Stats {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = |p: f64| {
        let index = ((p * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len()) - 1;
        sorted[index]
    };
    Stats {
        p50: rank(0.50),
        p99: rank(0.99),
        max: sorted[sorted.len() - 1],
    }
}
