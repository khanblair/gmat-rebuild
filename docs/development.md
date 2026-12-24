# Development

Only the workspace skeleton exists. Every command marked `(planned)` is confirmed or replaced in phase P0.

## Required tools

| Tool | Minimum | Check | Seen on the first dev Mac (2026-12-22) |
| --- | --- | --- | --- |
| macOS | 14.5 (proposed, from GMAT's build settings) | `sw_vers` | 27.3 |
| Xcode | 27 (proposed) | `xcodebuild -version` | 27.0 |
| Rust | 1.100.1 (GPUI Kit needs 1.100) | `rustc --version` in the repository | installed |
| CMake | 3.19 | `cmake --version` | 4.3.2 |
| SWIG | 4.4.1, only for GMAT's Python or Java API | `swig -version` | not installed |
| gfortran | for IPOPT's linear solver (P6) and MSISE-86 | `gfortran --version` | not installed |
| Node and Bun | v2 phone app only | `node --version` | 25.9, 1.3.14 |
| Stock GMAT R2026a | parity baseline (universal x86_64 and arm64, signed with NASA's Developer ID and notarized) | run from a copy with `bin/GmatConsole --run <script>` | not installed (installed app is R2025a); R2026a package unpacked at `third_party/gmat-mac` (ignored by git), where Python, MATLAB and proprietary plugins fail to load |
| Rosetta 2 | not needed for stock GMAT R2026a (universal app) | `arch -x86_64 /usr/bin/true` | present |
| Apple Metal Toolchain | builds GPUI shaders | `xcrun -sdk macosx metal --version` | not installed |
| gitleaks | secret scan | `gitleaks version` | present |

The R2026a Mac package on SourceForge is named `gmat-mac-x64`, which is misleading: the package is universal (x86_64 and arm64), signed with NASA's Developer ID and notarized, so Rosetta 2 is not needed on Apple Silicon. A native arm64 build of the R2026a source gives a Hohmann report identical to the stock package's.

## First-time setup (planned)

1. Clone the repository, then turn on the commit hook: `git config core.hooksPath .githooks` (check it with `sh scripts/test-commit-hook`).
2. `scripts/fetch-deps` downloads GMAT R2026a and native libraries and checks SHA-256.
3. `scripts/build-engine` builds GMAT with `GMAT_INCLUDE_GUI=OFF`, then the engine host. Expect a long first build.
4. `cargo build`
5. `cargo run -p app-desktop` opens the window.

## Workspace layout

See [project-structure.md](project-structure.md). One crate is run with `cargo run -p <name>`.

## Dev mode

`cargo run -p app-desktop` (planned). There is no server and no port in v1.

## Environment variables

Used only by developers and live tests. The app itself reads keys from the Keychain. The key names are specific to this project so that agent tools on the same machine do not pick them up; set them only for a live test, never in a shell profile. Names go in `.env.example`; values never go into the repository.

| Name | Purpose | Placeholder | Required |
| --- | --- | --- | --- |
| `GMAT_STOCK_DIR` | Stock GMAT folder for parity runs | `/path/to/GMAT R2026a` | For parity |
| `GMAT_TEST_ANTHROPIC_API_KEY` | Live provider test | `your-key` | No |
| `GMAT_TEST_OPENAI_API_KEY` | Live provider test | `your-key` | No |
| `GMAT_TEST_OPENROUTER_API_KEY` | Live provider test | `your-key` | No |
| `GMAT_TEST_DEEPSEEK_API_KEY` | Live provider test | `your-key` | No |
| `GMAT_TEST_GEMINI_API_KEY` | Live provider test | `your-key` | No |

## Real services in dev

Only AI providers. Live tests cost money, so they are off by default and started by hand. Use a separate key with a spending limit.

## Everyday commands

CI (`.github/workflows/ci.yml`) runs the checks on every pull request. On a push to `main` the release workflow runs the same checks.

| Task | Command |
| --- | --- |
| Run | `cargo run -p app-desktop` (planned) |
| Format check | `cargo fmt --check` |
| Lint | `cargo clippy --all-targets -- -D warnings` |
| All tests | `cargo test` |
| One test | `cargo test -p app-core permissions` |
| Coverage | `cargo llvm-cov` (planned) |
| Dependency check | `cargo deny check` (CI pins cargo-deny 0.20.2; policy in `deny.toml`) |
| Commit size | `sh scripts/check-commit-size <base> <head>` |
| Prove the checks fail | `sh scripts/test-ci-checks` |
| Parity run | `sh scripts/parity run --engine <folder> --samples <folder> --out <folder>` |
| Full stock baseline | On GitHub only, workflow `Stock baseline`: every sample on arm64 twice and x86_64 once |
| Engine host | `sh scripts/build-engine-host <engine folder>`, then `sh scripts/test-engine-host <engine folder>` (needs a built engine, so not in CI) |
| Optional plugins | `cargo build -p app-cli`, then `sh scripts/test-plugins` (needs a built engine and host, so not in CI) |
| Docs, comment and interface text check | `sh scripts/lint-text` |

## Testing notes

- End-to-end tests need a built engine host.
- Fixtures are in `tests/fixtures/`; a test copies them to a temporary folder before changing them.
- Stock GMAT writes `output/GmatLog.txt` inside its own folder even when output is redirected, so parity runs use a copy of the install.
- GMAT exits 0 when a targeter fails to converge. Tests read solver status.
- The parity tool clones the engine for each worker, copies raw output to the run folder, and records normalized hashes with `sh scripts/parity record`.

## Production builds (planned)

`scripts/build-release` makes a signed `.app` in a `.dmg` for Apple Silicon. Intel Macs are not a v1 target (proposed).

## Signing

An Apple Developer ID certificate and notarization credentials, kept in the CI secret store. Only the maintainer can sign a release.

## Versions

Semantic versioning, starting at 0.1.0. The release workflow sets the patch number: one above the newest release of the same `MAJOR.MINOR` (`scripts/stamp-version`). To start a new series, change the version in `Cargo.toml`. The version in the repository is not updated after a release. Each release records the GMAT version it contains.

## Releases

Every push to `main` publishes a release, so merging a pull request releases it. `.github/workflows/release.yml` runs the CI checks, sets the version, builds Xerces, GMAT and the engine host from source, runs a sample mission with that engine, packages the app, then creates the tag `v<version>` and a GitHub Release with the zip and `SHA256SUMS`. A commit that is already part of a release is not published again. It takes about 40 minutes. The text at the top of each release is `scripts/bundle/release-notes.md`. Running it by hand (Actions, Release, Run workflow) is a dry run that publishes nothing. Releases are not signed or notarized until P7-05, and are marked pre-release while the version starts with 0.

Publish only what the workflow built. A package made with `scripts/package-release` on a developer Mac holds that Mac's home folder paths in its binaries. CI and the release job run on `macos-26`, because GitHub often had no `macos-15` runner.

The app ships no GMAT data, samples or help. It looks for the user's GMAT R2026a in `GMAT_DATA`, then the saved choice, then `/Applications` and `~/Applications`, and Settings, GMAT engine has a button to choose the folder.

1. Full parity run and test suite pass.
2. Security checklist in [security.md](security.md).
3. Update the change log and version.
4. Build, sign, notarize, publish checksums.
5. Smoke test on a clean Mac: open, run the Hohmann sample, ask the agent one question.
6. Rollback: withdraw the release and restore the previous download.

## Website and icon

The site at `https://khanblair.github.io/gmat-rebuild/` is plain HTML, CSS and JavaScript in `site/`. `sh scripts/build-site <new folder>` assembles it with the fonts and images; open it through a local web server. `.github/workflows/pages.yml` deploys it when those files change on `main`. The download section reads the newest release from the GitHub API when the page loads.

The app icon source is `assets/brand/periapsis.svg`. After changing it, run `sh scripts/make-icon` and commit `scripts/bundle/AppIcon.icns` and the two PNG files.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| Stock GMAT Python interface does not load | It expects the python.org 3.12 framework | Install that build and point the startup file at it |
| Run succeeds but results look wrong | A solver did not converge | Read the warnings and solver status |
| Stock GMAT app is blocked by macOS | R2026a is signed and notarized | For an older release, follow NASA's note in the download |
| Sample needs VF13ad or SNOPT | Plugin not published | Swap to Yukon until our stand-ins exist; check the answer |
| Sample needs MATLAB | Licensed software | Supply your own copy |
