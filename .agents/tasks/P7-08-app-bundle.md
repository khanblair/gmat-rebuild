# P7-08: the app bundle

Worker: Haiku.

## Goal

A script builds `Periapsis.app` from a finished release build, with no GMAT data, samples or help (the app finds
the user's own GMAT, task P7-09). Read `docs/architecture.md` (app bundle) and `engine-host/README.md`.

- Layout: `Contents/MacOS/periapsis` (the `app-desktop` binary), `Contents/Info.plist` (bundle id
  `io.github.khanblair.periapsis`, name Periapsis, minimum macOS 14.5, version from the workspace), and under
  `Contents/Resources/`: our engine (bin, libraries, plugins and the folders it needs to start, taken from
  `build/engine/gmat`, without `data`, `samples`, `docs`, `matlab`) and `engine-host`, `openframes-save`.
  Include `LICENSE`, `NOTICE` and `THIRD-PARTY-NOTICES.txt`.
- `engine-host` and `openframes-save` hold absolute library paths into `build/engine`. Rewrite every absolute
  path into the build or a local folder with `install_name_tool` to `@loader_path` paths, then ad hoc sign
  (`codesign --force -s -`), which Apple Silicon needs after a rewrite. The script fails if `otool -L` still
  shows a path under the project folder or the home folder. Libraries outside the system that the engine needs
  (for example from Homebrew) are copied in and rewritten the same way.
- The app uses the bundled host and engine when `GMAT_HOST` and `GMAT_ENGINE` are not set.
- `scripts/package-release` builds the bundle and zips it as `periapsis-<version>-macos-arm64.zip` with
  `ditto -c -k --keepParent`, keeping checksums. When `PERIAPSIS_SIGNING_KEY` is set it also runs
  `cargo run --release -p updater --bin sign-release` for the zip (read that crate for its arguments).

## Files you may edit

- `scripts/package-release`, `scripts/test-package-release`, a new `scripts/make-app-bundle`, a new
  `scripts/bundle/Info.plist`
- `crates/app-desktop/src/run_config.rs`, `run_config_tests.rs` (another worker changed them earlier: keep that)

## Done when

- `test-package-release` covers the layout, the excluded folders and the path check with made-up inputs.
- A test for the bundled default paths in `run_config`.

## Rules for this run

Do not run cargo, cmake, the scripts you write or any build: the lead does. Commands you may run: `rg`, `ls`,
`cat`, `wc -l`, `otool -L`, `sh -n`. No pipes or chained commands. Edit only the files listed; never change
`build/` or `third_party/`. Simple English, no em-dashes or emoji. End with the report format in AGENTS.md.

## Also

Python is not copied into the bundle: the Python plugins keep their link to the user's own Python and must be
allowed by the path check. Say how the app behaves when that Python is missing.
