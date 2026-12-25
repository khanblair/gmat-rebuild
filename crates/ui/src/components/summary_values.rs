//! Reads the state numbers out of GMAT's command summary text, for the figures and tables of the
//! summary view. The text has fixed `NAME = value unit` pairs. Nothing is computed here: a value
//! is GMAT's own number, only rounded for display, and the view keeps the full text one click
//! away. Text of another shape gives `None`, and the view then shows the text itself.

/// One number of the state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StateValue {
    pub(crate) name: &'static str,
    /// GMAT's digits, as printed.
    pub(crate) raw: String,
    pub(crate) unit: &'static str,
}

/// The parts of a summary the view lays out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SummaryValues {
    /// The UTC epoch in GMAT's Gregorian form.
    pub(crate) epoch: Option<String>,
    pub(crate) coordinate_system: Option<String>,
    pub(crate) cartesian: Vec<StateValue>,
    pub(crate) keplerian: Vec<StateValue>,
    pub(crate) rmag: Option<StateValue>,
    pub(crate) vmag: Option<StateValue>,
}

const CARTESIAN: [&str; 6] = ["X", "Y", "Z", "VX", "VY", "VZ"];
const KEPLERIAN: [&str; 6] = ["SMA", "ECC", "INC", "RAAN", "AOP", "TA"];

/// The state in `text`, or `None` when it does not hold a whole Cartesian state.
pub(crate) fn parse_summary(text: &str) -> Option<SummaryValues> {
    // A summary that lists more than one spacecraft is left as text, so no table mixes them.
    let spacecraft = text
        .lines()
        .filter(|line| {
            // `Spacecraft : Sat` names one; `Spacecraft Properties` heads a section.
            let rest = line.trim_start().strip_prefix("Spacecraft");
            rest.is_some_and(|rest| rest.trim_start().starts_with(':'))
        })
        .count();
    if spacecraft > 1 {
        return None;
    }
    let mut values = SummaryValues::default();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Coordinate System:") {
            values.coordinate_system = Some(rest.trim().to_owned());
        } else if let Some(rest) = trimmed.strip_prefix("UTC Epoch:") {
            values.epoch = gregorian(rest);
        }
        let words: Vec<&str> = trimmed.split_whitespace().collect();
        for (at, name) in words.iter().enumerate() {
            if words.get(at + 1) != Some(&"=") {
                continue;
            }
            let Some(raw) = words.get(at + 2).filter(|raw| raw.parse::<f64>().is_ok()) else {
                continue;
            };
            let value = |name: &'static str| StateValue {
                name,
                raw: (*raw).to_owned(),
                unit: unit_of(words.get(at + 3).copied()),
            };
            if let Some(known) = CARTESIAN.iter().find(|known| *known == name) {
                values.cartesian.push(value(known));
            } else if let Some(known) = KEPLERIAN.iter().find(|known| *known == name) {
                values.keplerian.push(value(known));
            } else if *name == "RMAG" {
                values.rmag = Some(value("RMAG"));
            } else if *name == "VMAG" {
                values.vmag = Some(value("VMAG"));
            }
        }
    }
    (values.cartesian.len() == CARTESIAN.len()).then_some(values)
}

/// The first four words of an epoch line: day, month, year and time.
fn gregorian(rest: &str) -> Option<String> {
    let words: Vec<&str> = rest.split_whitespace().take(4).collect();
    (words.len() == 4).then(|| format!("{} UTC", words.join(" ")))
}

/// The units of the state, written the short way. Other words are the next column.
fn unit_of(word: Option<&str>) -> &'static str {
    match word {
        Some("km") => "km",
        Some("km/sec" | "km/s") => "km/s",
        Some("deg") => "deg",
        _ => "",
    }
}

/// `raw` rounded to `places` decimals, with a comma between each three whole digits. Text that is
/// not a number is returned as it is.
pub(crate) fn rounded(raw: &str, places: usize) -> String {
    let Ok(number) = raw.parse::<f64>() else {
        return raw.to_owned();
    };
    let fixed = format!("{number:.places$}");
    let (sign, digits) = match fixed.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", fixed.as_str()),
    };
    let (whole, decimals) = digits.split_once('.').unwrap_or((digits, ""));
    let mut grouped = String::new();
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let point = if decimals.is_empty() { "" } else { "." };
    format!("{sign}{grouped}{point}{decimals}")
}

/// Decimals shown for a value: angles and positions 4, velocities and eccentricity 6.
pub(crate) fn places_of(name: &str) -> usize {
    match name {
        "VX" | "VY" | "VZ" | "ECC" => 6,
        "RMAG" => 3,
        "VMAG" => 5,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_summary, rounded};

    const TEXT: &str = "
        Spacecraft       : Sat
        Coordinate System: EarthMJ2000Eq
        Spacecraft Properties
        UTC Epoch:    01 Jan 2027 12:45:28.935      31407.0315848957
        X  =   6693.3000000043 km             SMA  =   6700.0000000049 km
        Y  =  -0.0000045068413 km             ECC  =   0.0010000000001
        Z  =   0.0000000000000 km             INC  =   0.0000000000000 deg
        VX =   0.0000000051970 km/sec         RAAN =   0.0000000000000 deg
        VY =   7.7208618378812 km/sec         AOP  =   360.00000000000 deg
        VZ =   0.0000000000000 km/sec         TA   =   360.00000000000 deg
        RMAG =   6693.3000000043 km           Mean Motion        =   1.15e-03 deg/sec
        VMAG =   7.7208618378812 km/s         Beta Angle         =  -23.02 deg
    ";

    #[test]
    fn gmat_state_text_gives_both_tables_and_the_figures() {
        let values = parse_summary(TEXT).expect("a state");
        assert_eq!(
            values.epoch.as_deref(),
            Some("01 Jan 2027 12:45:28.935 UTC")
        );
        assert_eq!(values.coordinate_system.as_deref(), Some("EarthMJ2000Eq"));
        assert_eq!(values.cartesian.len(), 6);
        assert_eq!(values.keplerian.len(), 6);
        assert_eq!(values.keplerian[1].unit, "");
        assert_eq!(values.cartesian[3].unit, "km/s");
        assert_eq!(values.rmag.expect("RMAG").raw, "6693.3000000043");
        assert_eq!(values.vmag.expect("VMAG").unit, "km/s");
    }

    #[test]
    fn other_text_and_two_spacecraft_stay_as_text() {
        assert_eq!(parse_summary("Vary TOI"), None);
        let twice = format!("{TEXT}\n        Spacecraft       : Other\n");
        assert_eq!(parse_summary(&twice), None);
    }

    #[test]
    fn values_round_and_group_thousands() {
        assert_eq!(rounded("-42164.17671", 4), "-42,164.1767");
        assert_eq!(rounded("1234567", 0), "1,234,567");
        assert_eq!(rounded("0.0000200", 6), "0.000020");
        assert_eq!(rounded("n/a", 4), "n/a");
    }
}
