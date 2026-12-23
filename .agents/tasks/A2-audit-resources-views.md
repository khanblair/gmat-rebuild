# A2: audit P3-01 and P2-04 against their done-when lines (read only)

Read `docs/build-plan.md` (P2, P3), `docs/scope/gmat-parity.md` and the code. Change nothing and run no
build or test.

1. P3-01 "Field lists and generic forms from the engine. Every field of all 59 types is reachable."
   Follow a field from `engine-host/describe.cpp` to the panel. Report every kind of field or resource
   type that the panel drops, truncates, shows but cannot write, or writes wrongly, with file and line.
   Say whether any test covers all the types.
2. P2-04 "Animation, dynamic data display, tiling. Each GMAT control has an equivalent." List GMAT's
   own controls for orbit and ground track animation and plot windows (read the GMAT GUI sources under
   `third_party/gmat/src/gui`, read only) and say which have an equivalent in `crates/viz` and
   `crates/app-desktop` and which do not.

Report only what you can support from the code, ordered by severity.
