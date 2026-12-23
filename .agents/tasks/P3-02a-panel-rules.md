# P3-02a: panel fixes from the UI rules check

Worker: Claude Haiku.

## Goal

P3-02 reads "panels pass the check in `ui-rules.md`". Fix these findings. Read `docs/ui-rules.md` and
`docs/ui-tokens.md` first, and use the components and tokens already in `crates/ui`.

1. Two filled accent buttons: in `resource_panel/controls.rs` the selected choice is `.primary()` beside
   the primary Apply button. Make the selected choice secondary or outline with a check icon
   (CircleCheck), and keep the ", selected" accessibility label. Apply stays the one primary button.
2. Button labels that are not verbs: "Help" (in `resource_panel.rs` and `command_panel.rs`) becomes
   "Open help"; "Summary" (`command_panel.rs`) becomes "Show summary". Update the tests that look for
   the old labels.
3. A resource that fails to load leaves the previous resource's fields on screen, and no loading state
   shows. In `crates/app-desktop/src/resource_events.rs`, show the loading state before the fetch
   (`ResourceForm` has a loading state) and on failure show the error in the panel body with the CircleX
   icon in the danger colour, with none of the old fields.
4. The coordinate system picker in `command_summary_view.rs` needs a visible label "Coordinate system".
5. Magic numbers: `truncation.rs` (`22.0`) and `field_row.rs` (`px(2.0)`): use a token, or a named
   constant with a comment that says what it is when no token fits.

## Files you may edit

`crates/ui/src/components/`: `resource_panel.rs`, `resource_panel/`, `resource_form_model.rs`,
`command_panel.rs`, `command_summary_view.rs`, `truncation.rs` (find it with `rg --files`),
`field_row.rs`. `crates/app-desktop/src/`: `resource_events.rs`, `resource_tests.rs`,
`summary_window_tests.rs`, `summary_tests.rs`, `help_window_tests.rs`. `crates/ui/tests/`:
`resource_panel.rs`, `resource_panel_sections.rs`, `command_panel.rs`, `command_summary_view.rs`,
`resource_form.rs`, `key_activation.rs`, `keyboard_focus.rs`, `keyboard_focus_lists.rs`, `common/`.
Do not edit `resource_catalog.rs` (another task has it).

`resource_panel.rs` and `resource_events.rs` are close to 500 lines: put new code in a new module.

## Done when

Each of the five findings is fixed, with a test for findings 1, 3 and 4.

## Write only

Other workers are writing other files in this folder. Run **no** build or test command. The lead builds
and tests afterwards and sends you any failures.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (split into a new file rather than deleting blank lines), functions under 60 lines, at most 5
function arguments.
