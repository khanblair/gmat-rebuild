# P7-10 part 1: updater core

Worker: Haiku.

## Goal

A library crate `crates/updater` (the manifest is written; do not edit it) with no window code. It will be wired
into the app later.

- A release on GitHub holds `periapsis-<version>-macos-arm64.zip` (the .app bundle), a manifest
  `update.json` (`version`, archive file name, `sha256`, size) and `update.json.sig` (Ed25519 signature of the
  manifest bytes, with `ring`).
- The public key is compiled in with `option_env!("PERIAPSIS_UPDATE_KEY")` (hex). With no key, the check says
  updates are not configured and does nothing.
- A `Transport` trait for fetching, with one implementation that runs `/usr/bin/curl` (https only, no other
  protocols, redirects only to https, size caps, timeouts). Tests use a fake transport: no network.
- `check(current_version)`: fetch manifest and signature, verify first, then parse; only a newer semantic version
  is an update. `download`: fetch the archive to a private temp folder, check size and SHA-256 against the signed
  manifest. `install(bundle_path, archive)`: unpack with `/usr/bin/ditto -x -k`, require exactly one `.app`,
  swap it with the running bundle by rename, keep the old one until the new one is in place, restore on failure.
  Refuse a bundle path that does not end in `.app` or is not writable. `restart(bundle_path)` uses `/usr/bin/open -n`.
- Two small binaries: `make-update-key` (prints the public key, writes the private key to a file mode 0600 that
  the owner names) and `sign-release` (reads the private key from the env var `PERIAPSIS_SIGNING_KEY`, writes
  `update.json` and its signature for a given zip). The private key is never printed or logged.
- SHA-256: use `ring::digest`.

## Files you may edit

- `crates/updater/src/` (all), `crates/updater/tests/`

## Done when

- Tests: bad signature, changed manifest, wrong hash, wrong size, older and equal version, a zip with no or two
  apps, a failed swap restores the old bundle.

## Rules for this run

Write code and tests only. Do not run cargo, cmake, or any build or test: the lead builds and runs them.
Commands you may run: `rg`, `ls`, `cat`, `wc -l`. No pipes or chained commands. Edit only the files listed.
The files already hold working code: read before you change. Files stay under 500 lines, functions under 60
lines and at most 5 arguments. Simple English in code and comments, no em-dashes or emoji.
If you add a module to `app-desktop` or `app-core`, do not edit `main.rs` or `lib.rs` unless listed: report the
`mod` line the lead must add. End with the report format in AGENTS.md, and list what you could not be sure compiles.
