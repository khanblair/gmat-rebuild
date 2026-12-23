use crate::error::UpdateError;

/// Lowercase hex text for the given bytes.
pub fn encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Bytes for the given hex text. Surrounding whitespace is ignored; both letter cases are accepted.
pub fn decode(text: &str) -> Result<Vec<u8>, UpdateError> {
    let text = text.trim();
    if !text.len().is_multiple_of(2) {
        return Err(UpdateError::InvalidHex);
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| -> Result<u8, UpdateError> { Ok((nibble(pair[0])? << 4) | nibble(pair[1])?) })
        .collect()
}

fn nibble(byte: u8) -> Result<u8, UpdateError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(UpdateError::InvalidHex),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_bytes() {
        let bytes = [0u8, 15, 16, 255];
        assert_eq!(encode(&bytes), "000f10ff");
        assert_eq!(decode("000F10FF\n").expect("decode"), bytes.to_vec());
    }

    #[test]
    fn rejects_odd_length_and_other_characters() {
        assert!(matches!(decode("abc"), Err(UpdateError::InvalidHex)));
        assert!(matches!(decode("zz"), Err(UpdateError::InvalidHex)));
    }
}
