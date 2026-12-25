# Task redesign-a-fix2: forms and the last gaps in the work area

Second and last fix round for your redesign-a delivery, from the lead's side-by-side screen review.
All rules of `redesign-a.md` and `redesign-a-fix.md` still hold, with the same file list. The
prototype is the design target. The list below is closed: fix these, and report anything else you
notice instead of changing it.

Prototype source (the lead gives its folder in the dispatch message): `proto/template.html`. The
form table is `FORMS` (about lines 563 to 591), the extra field names are `EXTRA` (about line 593),
the form markup is about lines 150 to 185 and the form logic about lines 1350 to 1367.

## Forms (the main gap: none of the eight resource types follows the prototype today)

F1. Section titles, field order and field labels as in `FORMS`, for Spacecraft, ChemicalTank,
ImpulsiveBurn, ForceModel, Propagator, DifferentialCorrector, OrbitView, XYPlot and ReportFile.
ChemicalTank and XYPlot have no layout today. Every other field the engine reports stays reachable,
in later sections after the prototype's ones.
Cause found by the lead: the Spacecraft layout lists `Element1` to `Element6`, which are not script
names, so SMA, ECC and the rest fall into "Other". Show the element fields that belong to the
current `DisplayStateType` (Keplerian, Cartesian and the other sets). Never hide a field the script
sets. Check every layout name against the names the engine really reports, and add a test that
fails when a primary field lands in "Other".
If a prototype key is not an engine field name (for example `FM`, `YVariables`, `SRP`), use the
engine's name for the same thing and say which in your report.

F2. Units from the prototype (`u`) where the field has that unit in GMAT. Check the GMAT help pages
the app already reads (`help_library`) or the source in `third_party/gmat` (read only). Guess none.

F3. Booleans are a dropdown (`true`, `false`), and the label appears once. Today a switch prints the
same label twice. Keep the engine default behaviour from A2. Other dropdowns only where the full
list of legal values is known; the current value always stays in the list.

F4. A label's hover text is the script name, such as `Sat.SMA` (prototype `title`).

F5. Epoch and ReportFile Filename are shown without quotes, and the quotes come back on write. Add a
round-trip test.

F6. A refused Apply scrolls its error text into view. Today it can sit below the fold.

F7. The solver form shows a default such as `DifferentialCorrectorDescribeProbe366.data`: the name
of the engine host's throwaway probe object. No probe name may reach the screen.

F8. Remove the note "Fields the script does not set are empty..." that now shows inside the
RESOURCES outline section. Keep the other catalog notes.

## Work area

W1. Outline highlight follows the active tab. Today a resource stays lit while the script tab is
active, and two rows stay lit with no tab open.

W2. Clicking a mission command opens the Command summary tab on that command (prototype about line
1177) and still opens the command panel for editing. Panel close button at the top right. Remove the
doubled headings (two "Burn").

W3. The command panel can no longer be resized (a regression from B10). Restore the splitter, with
about 40 percent as the default.

W4. Load error: the "Problems" strip under the script bar repeats the error with raw engine text and
is not in the prototype. Remove it once you confirm the script bar link and the message rows reach
every error. Strip `**** ERROR **** Interpreter Exception:` from the shown text (`engine_text`
already does this for other places). No message text may be lost.

W5. Messages: the app-built "Solver DC: converged" row has no time and sits above the engine rows.
Put it at the end with a time. Add run started and run finished rows from the record's real times.
The RMAG miss carries "km".

W6. Header: a run that did not converge shows the miss in the header line itself ("DC missed by
ECC 0.069422"). The separate "Did not converge: DC." strip under the header goes, as long as every
solver name it listed is still shown somewhere in the header or messages.

W7. Header and record show different durations for one run (0.1 s and 0.16 s). Use one source.

W8. Running header: add "of N" only if you can read the solver's MaximumIterations from the mission
or the engine.

W9. Wording: "Succeeded" (not "Completed"), "Synchronized" (not "In sync"), "Script modified" (not
"Changed in script"), unless `docs/ui-rules.md` fixes a term (then say so). Tests that move change
only the string.

W10. Record: burn figures titled by burn ("TOI") with "km/s" after the number, four decimals shown
in the big figures only; heading "Target DC goals, N of M iterations" (M only if readable); units
beside goal values. Before leaving out "Final ECC" and "Mission span", check whether the command
summary data of the run already holds them. No invented values.

W11. Report view: known units in column headers ("Sat.Earth.RMAG (km)"). Keep the digits as GMAT
wrote them.

W12. A plain text output file (for example `gmat_startup_file.txt`) opens in a tab named after the
file, not "Report, run 1". In the runs list the record, reports and plots come first.

W13. After collapsing Messages with a mouse click, a focus ring surrounds the whole left panel.
Find out why; a mouse click should draw no ring there. Keyboard focus must stay visible.

Decisions on your open questions: a collapsed block keeps its chevron visible; an edit the engine
cannot check is still written, with the note.

## Done when

- Each item is fixed, or your report says exactly what stops it.
- `cargo fmt --check`, `cargo clippy -p ui -p app-desktop -p app-core --all-targets -j 4 -- -D warnings`,
  `cargo test -p ui` and `cargo test -p app-desktop` pass.
- F1, F5, F6, W1 and W2 have tests.
- Screenshots in the scratchpad `shots/app/` with prefix `e-`: the Spacecraft form, one other form,
  a refused Apply, a load error and a run that did not converge (`ws6/` does not converge, `ws4/`
  fails to load).
