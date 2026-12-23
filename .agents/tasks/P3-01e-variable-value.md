# P3-01e: show and edit a Variable's value

Worker: Codex gpt-5.6-luna.

## Finding

A script sets a variable with a bare assignment in the header (`Create Variable x; x = 5;`, also
`GMAT x = 5;`, or an expression or a string on the right side). `assignment` in
`crates/app-core/src/script_resources.rs` only takes `name.field = value`, so the resource panel and
the `resource.*` actions never see the value. The engine names no field for it either (its `Value`
slot has no parameter text), so the value of a `Variable` or `String` cannot be edited from the window.

## Goal

For a `Variable` or `String` resource declared in the header, `resource.get` lists a field `Value` when
the header sets it by bare assignment, and `resource.set` on `Value` rewrites only the right side of
that statement, or adds the statement after the declaration when there is none. The same guards as
other writes apply (included files, one statement, no second statement or line break smuggled in the
value, size limits, undo). Rename and delete already handle these statements or must after this: check
and test it. `Array` elements are out of scope; say what happens to them today. Do not turn a mission
sequence assignment into a header field.

## Files you may edit

- `crates/app-core/src/script_resources.rs`, `script_resource_edit.rs`, `script_resource_tests.rs`,
  and other app-core `script_resource*` files

Another worker is editing `crates/app-core/src/action_resource.rs`: leave it alone. If it must change,
say exactly what in your report.

## Write only

Run **no** build or test command. The lead builds and tests afterwards and sends you any failures.

## Done when

Tests cover get, set, add, rename and delete for a Variable's value and a String's value.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines, functions under 60 lines, at most 5 function arguments.
