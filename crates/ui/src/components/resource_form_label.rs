//! Turns an engine field name such as `EccentricityAnomaly` into readable words.

/// Readable label for a field name: `EccentricityAnomaly` becomes `Eccentricity anomaly`.
///
/// Words are split at underscores, dashes, spaces and case changes. A word that is all capitals
/// (such as `SMA`) stays as it is. The exact engine name is shown elsewhere, so this only has to
/// read well.
#[must_use]
pub fn readable_label(name: &str) -> String {
    let mut out = String::new();
    for (index, word) in split_words(name).iter().enumerate() {
        let shown = if is_acronym(word) {
            word.clone()
        } else if index == 0 {
            capitalize(&word.to_lowercase())
        } else {
            word.to_lowercase()
        };
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&shown);
    }
    out
}

fn split_words(name: &str) -> Vec<String> {
    let chars: Vec<char> = name.chars().collect();
    let mut words = Vec::new();
    let mut current = String::new();
    for (index, &ch) in chars.iter().enumerate() {
        if matches!(ch, '_' | '-' | ' ') {
            flush(&mut words, &mut current);
            continue;
        }
        if index > 0 && !current.is_empty() && ch.is_uppercase() {
            let prev = chars[index - 1];
            let next_is_lower = chars.get(index + 1).is_some_and(|next| next.is_lowercase());
            if prev.is_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_uppercase() && next_is_lower)
            {
                flush(&mut words, &mut current);
            }
        }
        current.push(ch);
    }
    flush(&mut words, &mut current);
    words
}

fn flush(words: &mut Vec<String>, current: &mut String) {
    if !current.is_empty() {
        words.push(std::mem::take(current));
    }
}

/// Two or more letters, all capitals.
fn is_acronym(word: &str) -> bool {
    let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() >= 2 && letters.iter().all(|c| c.is_uppercase())
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::readable_label;

    #[test]
    fn camel_case_becomes_words() {
        assert_eq!(
            readable_label("EccentricityAnomaly"),
            "Eccentricity anomaly"
        );
    }

    #[test]
    fn capitals_stay_together() {
        assert_eq!(readable_label("SMA"), "SMA");
        assert_eq!(readable_label("SMAValue"), "SMA value");
    }

    #[test]
    fn underscores_split_words() {
        assert_eq!(readable_label("dry_mass"), "Dry mass");
    }
}
