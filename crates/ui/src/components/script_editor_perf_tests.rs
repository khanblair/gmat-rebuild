//! Timing of the script editor model on a 10,000-line script (budget: 16.7 ms per keystroke).
//!
//! This times only the model: the text edit a keystroke makes, and the line lookups the
//! editor runs around it. It does not time GPUI, layout, paint or the window, so the
//! numbers are a share of the budget, not the full keystroke-to-screen time.
//!
//! Run in release, one at a time:
//! `cargo test --release -p ui -- --ignored editor_model_keystroke_budget --nocapture`

use std::hint::black_box;
use std::time::{Duration, Instant};

use crate::components::script_editor_model::{line_end, line_offset, line_start};

const LINES: usize = 10_000;
const SAMPLES: usize = 2_000;
const BUDGET: Duration = Duration::from_micros(16_700);

fn script() -> String {
    let mut text = String::with_capacity(LINES * 32);
    for index in 0..LINES {
        text.push_str(&format!("  Sat{index}.Ex = {index}.5;\n"));
    }
    text
}

/// Median, 99th percentile and worst of the samples, printed under `label`.
/// Returns the 99th percentile.
fn report(label: &str, mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    let at = |percent: usize| samples[(samples.len() * percent / 100).min(samples.len() - 1)];
    let (median, p99, worst) = (at(50), at(99), at(100));
    println!("{label}: median {median:?}, p99 {p99:?}, worst {worst:?}");
    p99
}

/// Each keystroke: insert a character at the cursor, then find the cursor's line.
/// Insert and delete are timed alone; the keystroke time is insert plus line lookup.
#[test]
#[ignore = "timing run: release build only, see the module comment"]
fn editor_model_keystroke_budget() {
    let original = script();
    assert_eq!(
        original.lines().count(),
        LINES,
        "the timed script must have {LINES} lines"
    );
    let mut text = original.clone();
    let cursor = line_offset(&text, LINES / 2).expect("line present");
    let mut insert = Vec::with_capacity(SAMPLES);
    let mut delete = Vec::with_capacity(SAMPLES);
    let mut keystroke = Vec::with_capacity(SAMPLES);
    let mut lookup = Vec::with_capacity(SAMPLES);

    for _ in 0..SAMPLES {
        let started = Instant::now();
        text.insert(cursor, 'x');
        let insert_time = started.elapsed();

        let started = Instant::now();
        let range = black_box(line_start(&text, cursor)..line_end(&text, cursor + 1));
        let lookup_time = started.elapsed();
        black_box(range);

        insert.push(insert_time);
        keystroke.push(insert_time + lookup_time);

        let started = Instant::now();
        text.remove(cursor);
        delete.push(started.elapsed());
    }
    assert_eq!(text, original, "insert then delete must restore the script");

    for _ in 0..SAMPLES {
        let started = Instant::now();
        black_box(line_offset(&text, LINES - 1));
        lookup.push(started.elapsed());
    }

    report("insert one character (model)", insert);
    report("delete one character (model)", delete);
    report("line lookup at line 9,999 (model)", lookup);
    let keystroke_p99 = report("keystroke: insert + line range (model)", keystroke);
    assert!(
        keystroke_p99 < BUDGET,
        "model keystroke p99 {keystroke_p99:?} is over the {BUDGET:?} budget"
    );
}
