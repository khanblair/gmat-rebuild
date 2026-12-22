//! WCAG 2.1 contrast helpers for verifying theme color pairs.

/// Error returned when a hex color string cannot be parsed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid hex color: {0}")]
pub struct HexParseError(String);

/// Parses `#RRGGBB` or `#RRGGBBAA` into normalized sRGB channels `(r, g, b)` in `0.0..=1.0`.
pub fn parse_hex_rgb(input: &str) -> Result<(f64, f64, f64), HexParseError> {
    let hex = input
        .strip_prefix('#')
        .ok_or_else(|| HexParseError(input.to_owned()))?;
    if !matches!(hex.len(), 6 | 8) || !hex.is_ascii() {
        return Err(HexParseError(input.to_owned()));
    }
    let parse_byte = |start: usize| {
        u8::from_str_radix(&hex[start..start + 2], 16)
            .map(|value| f64::from(value) / 255.0)
            .map_err(|_| HexParseError(input.to_owned()))
    };
    Ok((parse_byte(0)?, parse_byte(2)?, parse_byte(4)?))
}

/// Converts a normalized sRGB channel value to linear luminance.
fn linearize(channel: f64) -> f64 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

/// Computes the WCAG relative luminance of a normalized sRGB triple.
pub fn relative_luminance(r: f64, g: f64, b: f64) -> f64 {
    0.2126 * linearize(r) + 0.7152 * linearize(g) + 0.0722 * linearize(b)
}

/// Computes the WCAG contrast ratio between two hex color strings.
pub fn contrast_ratio(first_hex: &str, second_hex: &str) -> Result<f64, HexParseError> {
    let (r1, g1, b1) = parse_hex_rgb(first_hex)?;
    let (r2, g2, b2) = parse_hex_rgb(second_hex)?;
    let l1 = relative_luminance(r1, g1, b1);
    let l2 = relative_luminance(r2, g2, b2);
    let (lighter, darker) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    Ok((lighter + 0.05) / (darker + 0.05))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_and_white_contrast_is_twenty_one() {
        let ratio = contrast_ratio("#FFFFFF", "#000000").expect("valid hex");
        assert!((ratio - 21.0).abs() < 1e-6);
    }

    #[test]
    fn rejects_invalid_hex_strings() {
        assert!(parse_hex_rgb("FFFFFF").is_err());
        assert!(parse_hex_rgb("#FFF").is_err());
        assert!(parse_hex_rgb("#GGGGGG").is_err());
    }
}
