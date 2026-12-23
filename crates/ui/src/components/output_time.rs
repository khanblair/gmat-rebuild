//! Start time text for a run row. The stored value is UTC; the row shows it as `MM-DD HH:MM UTC`.

/// Shows a stored start time such as `2026-12-23T16:12:05.123Z` as `12-23 16:12 UTC`. A value of
/// another shape is returned as it is.
pub(crate) fn display_started_at(stored: &str) -> String {
    short_utc(stored).unwrap_or_else(|| stored.to_owned())
}

/// `YYYY-MM-DDTHH:MM:SS[.fff]Z` becomes `MM-DD HH:MM UTC`; any other shape gives `None`.
fn short_utc(stored: &str) -> Option<String> {
    let (date, clock) = stored.split_once('T')?;
    let clock = clock.strip_suffix('Z')?;
    let date_parts: Vec<&str> = date.split('-').collect();
    let [year, month, day] = date_parts.as_slice() else {
        return None;
    };
    let mut time_parts = clock.split(':');
    let (hour, minute, second) = (time_parts.next()?, time_parts.next()?, time_parts.next()?);
    if time_parts.next().is_some() {
        return None;
    }
    let (whole_second, fraction) = match second.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (second, None),
    };
    let fields_ok = is_digits(year, 4)
        && is_digits(month, 2)
        && is_digits(day, 2)
        && is_digits(hour, 2)
        && is_digits(minute, 2)
        && is_digits(whole_second, 2)
        && fraction.is_none_or(|digits| !digits.is_empty() && is_digits(digits, digits.len()));
    fields_ok.then(|| format!("{month}-{day} {hour}:{minute} UTC"))
}

fn is_digits(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::display_started_at;

    #[test]
    fn stored_utc_value_shows_month_day_and_minute_in_utc() {
        assert_eq!(
            display_started_at("2026-12-23T16:12:05.123Z"),
            "12-23 16:12 UTC"
        );
        assert_eq!(
            display_started_at("2026-12-23T16:12:05Z"),
            "12-23 16:12 UTC"
        );
    }

    #[test]
    fn value_of_another_shape_is_shown_as_it_is() {
        assert_eq!(display_started_at("2026-12-23 16:12"), "2026-12-23 16:12");
        assert_eq!(display_started_at("yesterday"), "yesterday");
        assert_eq!(
            display_started_at("2026-12-23T16:12:05+03:00"),
            "2026-12-23T16:12:05+03:00"
        );
    }
}
