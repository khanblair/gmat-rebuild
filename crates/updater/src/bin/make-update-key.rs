//! Makes an update key pair.
//!
//! Usage: `make-update-key <private-key-file>`
//!
//! Writes the private key (hex PKCS#8) to the named file, which must not exist yet. The file
//! gets mode 0600. Prints only the public key (hex), which goes into the build as
//! `PERIAPSIS_UPDATE_KEY`. The private key is never printed.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(out) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: make-update-key <private-key-file>");
        return ExitCode::FAILURE;
    };
    match run(&out) {
        Ok(public_hex) => {
            println!("{public_hex}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("make-update-key: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(out: &Path) -> Result<String, String> {
    let (private_hex, public_hex) =
        updater::keys::generate_key_pair_hex().map_err(|err| err.to_string())?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(out)
        .map_err(|err| format!("could not create {}: {err}", out.display()))?;
    if let Err(err) = file.write_all(format!("{private_hex}\n").as_bytes()) {
        let _ = fs::remove_file(out);
        return Err(format!("could not write {}: {err}", out.display()));
    }
    Ok(public_hex)
}
