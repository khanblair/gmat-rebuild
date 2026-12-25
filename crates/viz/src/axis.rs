//! Axis ranges and "nice" tick positions for XY plots.

/// Number of ticks the axis aims for. The real count can differ a little.
const TARGET_TICKS: f64 = 5.0;
/// Hard cap on ticks, so a bad range cannot build many labels.
const MAX_TICKS: usize = 50;

/// One labelled position on an axis.
#[derive(Debug, Clone, PartialEq)]
pub struct AxisTick {
    /// Data value at this tick.
    pub value: f64,
    /// Position along the axis: 0.0 at `lo`, 1.0 at `hi`.
    pub fraction: f64,
    /// Text shown for the tick.
    pub label: String,
}

/// Lowest and highest value an axis shows. `lo` is always below `hi`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisRange {
    lo: f64,
    hi: f64,
}

impl AxisRange {
    /// Builds a range that contains both finite values.
    ///
    /// Equal values get a band around them, so the range is never empty.
    pub fn around(a: f64, b: f64) -> Self {
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        if lo < hi {
            return Self { lo, hi };
        }
        let pad = if lo == 0.0 {
            1.0
        } else {
            (lo.abs() * 0.5).max(f64::MIN_POSITIVE)
        };
        Self {
            lo: (lo - pad).max(-f64::MAX),
            hi: (hi + pad).min(f64::MAX),
        }
    }

    /// Lowest value on the axis.
    pub fn lo(&self) -> f64 {
        self.lo
    }

    /// Highest value on the axis.
    pub fn hi(&self) -> f64 {
        self.hi
    }

    /// Position of `value` along the axis: 0.0 at `lo`, 1.0 at `hi`.
    ///
    /// When `hi - lo` is too large for f64, the maths runs on halved values.
    pub fn fraction(&self, value: f64) -> f64 {
        let span = self.hi - self.lo;
        if span.is_finite() && span > 0.0 {
            (value - self.lo) / span
        } else {
            let half_lo = self.lo * 0.5;
            (value * 0.5 - half_lo) / (self.hi * 0.5 - half_lo)
        }
    }

    /// This range widened to the tick step on both sides, so the lowest and highest values
    /// sit inside the plot and the ends are labelled. A range too wide to step stays.
    #[must_use]
    pub fn nice(&self) -> Self {
        let span = self.hi - self.lo;
        if !span.is_finite() {
            return *self;
        }
        let step = nice_step(span / TARGET_TICKS);
        let lo = (self.lo / step).floor() * step;
        let hi = (self.hi / step).ceil() * step;
        if lo.is_finite() && hi.is_finite() && lo < hi {
            Self { lo, hi }
        } else {
            *self
        }
    }

    /// Nice tick positions inside the range, each with its label.
    pub fn ticks(&self) -> Vec<AxisTick> {
        // Halved values keep the span finite when it would overflow.
        let (a, b, scale) = if (self.hi - self.lo).is_finite() {
            (self.lo, self.hi, 1.0)
        } else {
            (self.lo * 0.5, self.hi * 0.5, 2.0)
        };
        let raw_step = (b - a) / TARGET_TICKS;
        let step = nice_step(raw_step);
        let mut ticks = Vec::new();
        if step.is_finite() && step > 0.0 {
            let start = (a / step).ceil() * step;
            let limit = b + step * 1e-9;
            let values = (0..MAX_TICKS)
                .map(|k| start + k as f64 * step)
                .take_while(|v| *v <= limit);
            ticks.extend(values.map(|v| self.tick(v * scale, step * scale)));
        }
        if ticks.is_empty() {
            ticks.push(self.tick(self.lo, self.hi - self.lo));
            ticks.push(self.tick(self.hi, self.hi - self.lo));
        }
        ticks
    }

    fn tick(&self, value: f64, step: f64) -> AxisTick {
        AxisTick {
            value,
            fraction: self.fraction(value),
            label: format_tick(value, step),
        }
    }
}

/// Smallest of 1, 2, 5 or 10 times a power of ten that is at least `raw`.
fn nice_step(raw: f64) -> f64 {
    if !(raw.is_finite() && raw > 0.0) {
        return f64::NAN;
    }
    let base = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|multiple| multiple * base)
        .find(|candidate| *candidate >= raw)
        .unwrap_or(10.0 * base)
}

/// Label text for a tick. Very large and very small values use exponent form.
fn format_tick(value: f64, step: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    let magnitude = value.abs();
    if !(1e-3..1e6).contains(&magnitude) {
        return format!("{value:.2e}");
    }
    let decimals = if step >= 1.0 || !step.is_finite() || step <= 0.0 {
        0
    } else {
        ((-step.log10()).ceil() as usize).min(12)
    };
    format!("{:.*}", decimals, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_values_get_a_band_around_them() {
        let range = AxisRange::around(3.0, 3.0);
        assert!(range.lo() < 3.0 && range.hi() > 3.0);
        let zero = AxisRange::around(0.0, 0.0);
        assert!(zero.lo() < 0.0 && zero.hi() > 0.0);
    }

    #[test]
    fn extreme_values_keep_a_finite_range() {
        let range = AxisRange::around(-f64::MAX, f64::MAX);
        assert!(range.lo().is_finite() && range.hi().is_finite());
        let fraction = range.fraction(0.0);
        assert!((fraction - 0.5).abs() < 1e-9);
        assert!(!range.ticks().is_empty());
    }

    #[test]
    fn tiny_values_still_get_ticks() {
        let range = AxisRange::around(1e-300, 3e-300);
        let ticks = range.ticks();
        assert!(ticks.len() >= 2);
        assert!(ticks.iter().all(|tick| tick.fraction.is_finite()));
    }

    #[test]
    fn ticks_are_nice_and_inside_the_range() {
        let range = AxisRange::around(0.0, 10.0);
        let values: Vec<f64> = range.ticks().iter().map(|t| t.value).collect();
        assert_eq!(values, vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
        let labels: Vec<String> = range.ticks().into_iter().map(|t| t.label).collect();
        assert_eq!(labels.first().map(String::as_str), Some("0"));
        assert_eq!(labels.last().map(String::as_str), Some("10"));
    }

    #[test]
    fn fractions_run_from_zero_to_one() {
        let range = AxisRange::around(-5.0, 15.0);
        assert_eq!(range.fraction(-5.0), 0.0);
        assert_eq!(range.fraction(15.0), 1.0);
        assert_eq!(range.fraction(5.0), 0.5);
    }

    #[test]
    fn small_steps_get_decimal_labels() {
        let range = AxisRange::around(0.0, 0.5);
        let labels: Vec<String> = range.ticks().into_iter().map(|t| t.label).collect();
        assert!(labels.contains(&"0.1".to_owned()));
    }
}
