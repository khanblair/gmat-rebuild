//! Reads one string value from an XML property list (`Info.plist`). No plist crate is used.

/// The `<string>` value that follows `<key>name</key>`, or `None` if the key is missing,
/// has no string value, or the value holds markup (entities are refused, not decoded).
pub fn string_value(xml: &str, name: &str) -> Option<String> {
    let key = format!("<key>{name}</key>");
    let after_key = &xml[xml.find(&key)? + key.len()..];
    // The value must come before the next key, so a missing value is not read from another key.
    let before_next_key = match after_key.find("<key>") {
        Some(index) => &after_key[..index],
        None => after_key,
    };
    let start = before_next_key.find("<string>")? + "<string>".len();
    let end = before_next_key[start..].find("</string>")? + start;
    let value = before_next_key[start..end].trim();
    if value.is_empty() || value.contains('<') || value.contains('&') {
        return None;
    }
    Some(value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLIST: &str = "<plist><dict>\n\t<key>CFBundleName</key>\n\t<string>App</string>\n\
        \t<key>CFBundleShortVersionString</key>\n\t<string> 0.2.0 </string>\n</dict></plist>";

    #[test]
    fn reads_the_value_after_the_key() {
        assert_eq!(
            string_value(PLIST, "CFBundleShortVersionString").as_deref(),
            Some("0.2.0")
        );
        assert_eq!(string_value(PLIST, "CFBundleName").as_deref(), Some("App"));
    }

    #[test]
    fn missing_key_or_value_gives_none() {
        assert_eq!(string_value(PLIST, "Missing"), None);
        let no_value = "<dict><key>A</key><key>B</key><string>x</string></dict>";
        assert_eq!(string_value(no_value, "A"), None);
    }

    #[test]
    fn markup_in_value_is_refused() {
        let entity = "<dict><key>A</key><string>1 &amp; 2</string></dict>";
        assert_eq!(string_value(entity, "A"), None);
    }
}
