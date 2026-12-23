# P3-01c: prove every resource type describes completely

Worker: Codex gpt-5.6-luna.

## Goal

P3-01 reads "Every field of all 59 types is reachable". `engine-host/describe.cpp` can skip a whole type
when creating a probe object fails, skip unreadable fields, drop duplicate names and cap a type at 1,000
fields, and no test looks at any of this on the real engine. Add a host test that asks for the whole
description and fails when: the number of types is not the number the engine registers for resources
(state how you get the expected list, from `docs/scope/gmat-parity.md` or the GMAT factories in
`third_party/gmat`, read only), a type was skipped, a type was cut at a limit, or a type skipped a field.
Where the engine truly cannot describe something, list it in the test by name with the reason, so a new
omission fails.

## Files you may edit

- `scripts/engine_host_tests/describe.py`

## Done when

The test names every expected type and every accepted omission.

## Write only

Other workers are writing in this folder at the same time, on other files. Run **no** build or test
command. Edit only your listed files. The lead builds and tests everything after all workers finish and
sends you any failures. If a test needs a new test file, put the file in your folder and give the `mod`
line in your report; `main.rs` belongs to the lead.

## Allowed commands

`rg`, `cat`, `ls`, `wc -l`, `rustfmt --edition 2024 --check <your files>`. Source files stay under 500
lines (move code into a new file rather than deleting blank lines), functions under 60 lines, at most
5 function arguments.
