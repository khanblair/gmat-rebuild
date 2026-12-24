# P7-14c: icon and links on Settings, About

Worker: Haiku.

## Goal

Settings, About shows the app icon and the name `Periapsis`, the existing version rows, and two buttons: `Website` and `Source code`. Each opens the default browser.

## Files you may edit

- `crates/app-desktop/src/panels/settings_pages.rs`
- `crates/app-desktop/src/panels/settings_about.rs` (new, if it keeps files within 500 lines and functions within 60)
- `crates/app-desktop/src/panels/mod.rs`
- the settings window test file that already tests this screen, or a new `_tests.rs` file beside it

Other workers are editing `site/`, `scripts/`, `.github/` and `assets/brand` at the same time. Leave those alone.

## Facts

- Website: `https://khanblair.github.io/gmat-rebuild/`. Source code: `https://github.com/khanblair/gmat-rebuild`.
- Icon: `assets/brand/periapsis.svg` exists. Embed it with `include_bytes!` and show it at 64 px with GPUI's image element (`gpui::Image::from_bytes` with `ImageFormat::Svg`, if that compiles; say so if it does not).
- Open a link with `cx.open_url`. GPUI's test context records it (`opened_url`), if available in this version.
- Use the components, spacing tokens and text styles the settings pages already use. Buttons are small and outline, like `Show in Finder`. Both buttons are reachable by Tab.
- Read `docs/code-standards.md` and `docs/ui-rules.md` first.

## Done when

- The About page shows the icon, name, rows and both buttons.
- A test proves each button opens its address (or, if the test context cannot show that, say why and test what you can).
- The commands below pass.

## Commands you may run

`cargo fmt -p app-desktop`, `cargo clippy -p app-desktop --all-targets --locked -- -D warnings`, `cargo test -p app-desktop <filter for your tests>`, `sh scripts/check-file-length`. Do not run the whole workspace. You are the only worker running cargo. Leave git alone. End with the report that the Workers section of `AGENTS.md` asks for.
