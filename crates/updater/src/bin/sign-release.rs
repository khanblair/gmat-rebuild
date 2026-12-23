//! Signs one release zip.
//!
//! Usage: `sign-release <version> <zip> <out-dir>`
//!
//! Reads the private key (hex PKCS#8) from the environment variable `PERIAPSIS_SIGNING_KEY`.
//! Writes `update.json` and `update.json.sig` into `<out-dir>`. The key is never printed.

use std::path::Path;
use std::process::ExitCode;

const KEY_ENV: &str = "PERIAPSIS_SIGNING_KEY";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [version, zip, out_dir] = args.as_slice() else {
        eprintln!("usage: sign-release <version> <zip> <out-dir>");
        return ExitCode::FAILURE;
    };
    match run(version, Path::new(zip), Path::new(out_dir)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("sign-release: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(version: &str, zip: &Path, out_dir: &Path) -> Result<(), String> {
    let key_text = std::env::var(KEY_ENV).map_err(|_| format!("{KEY_ENV} is not set"))?;
    let key = updater::keys::key_pair_from_hex(&key_text).map_err(|err| err.to_string())?;
    let manifest = updater::release::sign_release(&key, version, zip, out_dir)
        .map_err(|err| err.to_string())?;
    println!("signed {} {}", manifest.version, manifest.archive);
    Ok(())
}
