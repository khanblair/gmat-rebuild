use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};

use crate::error::UpdateError;
use crate::hex;

/// Public key in hex, compiled in at build time. Absent means updates are not configured.
pub const PUBLIC_KEY_HEX: Option<&str> = option_env!("PERIAPSIS_UPDATE_KEY");

const PUBLIC_KEY_LEN: usize = 32;

/// The compiled-in public key as bytes, or `None` when the build has no key.
pub fn compiled_public_key() -> Result<Option<Vec<u8>>, UpdateError> {
    public_key_from_hex(PUBLIC_KEY_HEX)
}

/// Reads a hex public key. Empty or missing text means no key.
pub fn public_key_from_hex(text: Option<&str>) -> Result<Option<Vec<u8>>, UpdateError> {
    let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    let key = hex::decode(text)?;
    if key.len() != PUBLIC_KEY_LEN {
        return Err(UpdateError::BadKey("a public key is 32 bytes".into()));
    }
    Ok(Some(key))
}

/// Makes a new key pair. Returns (private key in hex, public key in hex).
/// The caller must store the private key and never print it.
pub fn generate_key_pair_hex() -> Result<(String, String), UpdateError> {
    let document = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
        .map_err(|_| UpdateError::BadKey("could not generate a key".into()))?;
    let pair = Ed25519KeyPair::from_pkcs8(document.as_ref())
        .map_err(|_| UpdateError::BadKey("generated key did not load".into()))?;
    let public = hex::encode(pair.public_key().as_ref());
    Ok((hex::encode(document.as_ref()), public))
}

/// Loads a signing key from its hex PKCS#8 form. The error never shows the key.
pub fn key_pair_from_hex(text: &str) -> Result<Ed25519KeyPair, UpdateError> {
    let bytes = hex::decode(text)?;
    Ed25519KeyPair::from_pkcs8(&bytes)
        .map_err(|_| UpdateError::BadKey("signing key is not a valid Ed25519 PKCS#8 key".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_blank_key_means_not_configured() {
        assert!(public_key_from_hex(None).expect("none").is_none());
        assert!(public_key_from_hex(Some("  \n")).expect("blank").is_none());
    }

    #[test]
    fn key_of_wrong_length_is_refused() {
        assert!(matches!(
            public_key_from_hex(Some("abcd")),
            Err(UpdateError::BadKey(_))
        ));
    }

    #[test]
    fn generated_pair_round_trips() {
        let (private_hex, public_hex) = generate_key_pair_hex().expect("generate");
        let pair = key_pair_from_hex(&private_hex).expect("load");
        assert_eq!(hex::encode(pair.public_key().as_ref()), public_hex);
        let key = public_key_from_hex(Some(&public_hex)).expect("public");
        assert_eq!(key.map(|bytes| bytes.len()), Some(PUBLIC_KEY_LEN));
    }
}
