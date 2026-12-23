# UI-19: a full Settings screen with a theme switch

## Goal

Replace the small three-tab Settings dialog with a full Settings screen: a sidebar with search
on the left and the chosen page on the right. Add a theme switch: System, Light, Dark. Every
setting shown must have real behaviour behind it. No dead controls.

## Use the toolkit component

`gpui_kit::component::setting` (`Settings`, `SettingPage`, `SettingGroup`, `SettingItem`,
`SettingField`, `SettingsState`, `SelectIndex`). Read its source first:
`~/.cargo/registry/src/*/gpui-component-1.1.0/src/setting/`. It gives the sidebar, the search
field, pages, groups, dropdowns (`SettingField::dropdown`) and custom items
(`SettingItem::render`).

## The screen

- It covers the whole window (same overlay id `provider-settings-overlay`, frame id
  `provider-settings-dialog-frame`, no dim margin around it). The header row stays as it is now:
  title "Settings" and the close button `provider-settings-close`. Escape closes it.
- Sidebar width about 200 px. The screen must work in a 960x640 window.
- Pages, in this order:
  1. **Appearance**. Group "Theme": dropdown "Theme" with System, Light, Dark. Group "Resource
     fields": dropdown "GMAT script names" with "Always" and "On hover" (the setting that
     exists today).
  2. **Providers**: the existing `ProviderSettings` view, in a box with a fixed height so it
     does not collapse inside the scrolling page. All its controls stay reachable at 960x640.
  3. **Permissions**: the existing `render_settings_permissions` content. A rule change still
     emits `AgentPanelEvent::RuleChanged` as it does today.
  4. **GMAT engine**: read only. A status line ("Found" or the reason it cannot be used, from
     the validation in `run_config.rs`), the engine host path and the GMAT folder path the app
     is using. "Not set" when there is none.
  5. **Shortcuts**: one row per common action (open, save, run, stop, close tab, new mission if
     it exists, toggle panels, settings, help): the action's name and its current key binding
     drawn with the toolkit `Kbd`, read from the live keymap (not a typed list of keys). Leave
     out an action that has no binding. Read `actions.rs` and the key bindings; do not edit them.
  6. **Data**: the app data folder path (parent of `default_settings_path()`) and a button
     "Show in Finder" (`cx.reveal_path`). No delete buttons in this task.
  7. **About**: app version (`env!("CARGO_PKG_VERSION")`), GMAT reference version R2026a,
     licence Apache 2.0.

## Theme behaviour

- `UiSettings` in `ui_settings.rs` gets a theme value: `system` (default), `light`, `dark`.
  An unknown or missing value is `system`. Saving either setting keeps the other one.
- Choosing a theme applies it at once (`apply_theme_mode` for light and dark,
  `sync_system_theme` for system; both are in `crates/ui/src/theme.rs`, export from `lib.rs` if
  needed) and saves it in the background like the script name setting does.
- At start the stored theme is applied.
- When macOS changes appearance, the app follows only when the theme is `system`
  (`watch_appearance` in `shell.rs`).

## Which page opens

- The agent panel's provider button and `open_provider_settings` open **Providers**.
- The `OpenSettings` action (`settings_action` in `shell_actions.rs`) opens **Appearance**.

## Files you may edit

- `crates/app-desktop/src/panels/settings_overlay.rs` (you may split it into a
  `panels/settings_overlay/` folder or add `panels/settings_pages.rs`)
- `crates/app-desktop/src/ui_settings.rs`, `shell.rs`, `shell_provider_settings.rs`,
  `shell_actions.rs` (only `settings_action`), `resource_book.rs`, `provider_settings_wiring.rs`
- `crates/app-desktop/src/settings_dialog_tests.rs`, `provider_settings_tests.rs`
- `crates/app-desktop/src/main.rs` and `panels/mod.rs` (only your own `mod` lines)
- `crates/ui/src/components/settings_general.rs`, `settings_permissions.rs`,
  `provider_settings.rs`, `provider_settings_rows.rs`, `mod.rs` (only settings lines),
  `crates/ui/src/lib.rs` (only theme exports)

If `settings_general.rs` is no longer used, remove its `mod` and `pub use` lines and say so;
the lead deletes the file. `shell.rs` is at 498 lines and a source file may hold at most 500:
move things out of it (for example `watch_appearance` into `ui_settings.rs`, or group the
dialog fields into one struct) rather than add to it. Another worker is editing `app_menu.rs`,
`actions.rs`, `panels/status_bar.rs`, `script_pane*`, `script_editor*`: do not touch them.

## Tests (write first, as code; the lead runs them)

- Each page's controls sit inside the screen at 960x640; a click on a sidebar entry shows that
  page; the search field exists.
- Theme: each value round-trips through the file; an unknown value gives system; saving script
  names keeps the theme and the other way round; choosing Dark makes the theme dark at once;
  with Dark chosen an appearance change does not switch to light.
- Cmd+comma (the `OpenSettings` action) opens Appearance; the provider button opens Providers;
  Escape and the close button close the screen from every page.
- Keep what the existing provider and permission tests check.

## Rules

- Run no `cargo` command, no `rustfmt` and no build. Another worker is writing in this folder.
  The lead compiles and tests afterwards.
- The only shell commands you may run are `rg` and `ls`, one at a time, no pipes, no `cd`. Do
  not run `sed`, `cat`, `cp`, `mkdir`, `rm`, `find`, `head` or `tail`: two earlier workers did
  and broke their brief. Read files with the Read tool; change them with Edit or Write.
- Do not call the advisor tool. Do not kill any process. Never open `.env`.
- Limits: at most 5 function arguments, 60 lines per function, 500 lines per source file.
- Check every outside API against its source before you call it; you cannot compile.
- Plain, simple English in code and comments. No em-dashes, no emoji.

## Report

Files changed (one line each), outside APIs used with file and line, each section of this brief
met or not met, what is not verified, and questions.
