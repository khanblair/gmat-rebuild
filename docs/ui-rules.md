# UI rules

Values are in [ui-tokens.md](ui-tokens.md), components in [ui-registry.md](ui-registry.md). Desktop app for macOS; the phone app has its own rules in [mobile.md](mobile.md).

## Core rules

- One primary action per view.
- Use tokens and registry components before making anything new.
- Every view has loading, empty, error and success states.
- Everything works by keyboard and by pointer.
- Simple English. No emoji, no em-dashes.
- Quiet surfaces: thin lines, two shadow levels at most.
- Check every view at 960, 1280 and 1600 px wide with no clipped controls.

## UX benchmark

GMAT for where things are. Zed for editor speed. Nielsen's usability heuristics for review.

## Layout

```text
+------------------------------------------------------------------------+
| Toolbar: open, save, run, pause, stop        mission name, run status  |
+------------+--------------------------------------------+--------------+
| Resources  | Tabs: script, resource panels, plots,      | Agent        |
| Mission    | reports                                    | conversation |
| Output     |                                            | and actions  |
|            +--------------------------------------------+              |
|            | Messages                                   |              |
+------------+--------------------------------------------+--------------+
| Status bar: sync state, permission mode, model, engine version         |
+------------------------------------------------------------------------+
```

Panels can be resized, hidden and moved. The layout is saved per workspace. Narrow windows follow the tiers in the tokens.

## Rules per view

| View | Primary action | Empty | Error |
| --- | --- | --- | --- |
| Welcome | Open a mission | Recent missions and samples | A missing recent file can be removed |
| Resources tree | Open a resource | "Add a resource" | Item marked, message on hover and in panel |
| Mission tree | Edit a step | "Add the first command" | Failing command highlighted |
| Script editor | Run | New mission template | Underline the line, list in Messages |
| Resource panel | Apply | Not used | Message under the field, engine's wording |
| Plots | Open data table | "Run the mission to see this plot" | Say which data is missing |
| Messages | Jump to line | "No messages yet" | In time order, grouped by run; a filter shows errors alone |
| Output | Open report | "No runs yet" | Show the outcome and reason |
| Agent panel | Send | Three example requests for this mission | Provider error with cause and retry |
| Settings, providers | Paste a key and Save; the model is filled in and can be searched; then Test ("Save and test" while something is unsaved), with one line naming the next step | List of supported providers | Save, list or test result in one plain sentence |

Loading: show a progress state within 100 ms of any wait, with a way to cancel runs and agent turns.

## Key element anatomy

**Run status:** icon, outcome word, duration, button to open the record. For `not-converged`, the solver name and how far it missed.

**Agent tool row:** action in words ("Edit Hohmann.script"), target, state, expand for arguments and diff.

**Approval card:** what will happen, exact files or commands, diff, risk class in words, "Allow", "Deny", and "Allow edits for this session" only for `edit`. No default key allows an `external` action.

**Resource field:** label, value, unit, engine error, script name on hover.

## Interactions

| Action | Behavior |
| --- | --- |
| Delete a resource or step | Confirm, name what uses it, undo |
| Run with unsaved changes | Ask: save and run, or cancel |
| Stop a run | Immediate, no confirm |
| Unsynchronized script and form | Ask which side wins, show the difference |
| Change permission mode | Menu in the status bar, user only |
| Switch to `auto` | One-time explanation of what runs without asking |
| Delete all sessions and runs | Confirm with counts; cannot be undone |

## Feedback states

| State | Look | Copy pattern |
| --- | --- | --- |
| Loading | Inline spinner or skeleton | "Loading Hohmann.script" |
| Empty | Muted text and one button | What goes here, how to add it |
| Error | Danger icon by the thing that failed | What failed, why, what to do |
| Success | Status line or small toast | "Run finished: converged in 12 iterations" |

## Writing rules

Buttons start with a verb. Sentence case. Errors state the cause and the fix. Use GMAT's words for GMAT things (resource, mission sequence, command). Never say a run succeeded unless the outcome is `succeeded`.

## Accessibility

Contrast as in the tokens. Every control has a label. Full keyboard path, visible focus, logical order. Respect "Reduce motion" and "Increase contrast". Plots have a table view. Check VoiceOver on the main flows; GPUI's screen reader support must be verified in P0, and gaps recorded.

## Performance and resizing

Budgets are in [architecture.md](architecture.md). Trees, tables and message lists are virtualized. Resizing never loses scroll position or selection.

## Do and don't

| Do | Don't |
| --- | --- |
| Show units beside every number | Show a bare number |
| "Targeter did not converge: apogee off by 120 km" | "Something went wrong" |
| Keep the agent in its panel | Cover the editor with chat |
| Show the diff before an agent change lands | Change files silently |

## AI slop checklist

| Tell | Rule here |
| --- | --- |
| Gradient headers or hero panels | Flat surfaces only |
| Uniform card grids with icon circles | Trees, tables and forms; cards only for approvals |
| Emoji as icons | Lucide icons |
| Stock or generated illustrations | None |
| Placeholder copy | Real content or an empty state |
| Shadow on every panel | Shadows only on popovers and dialogs |
| Dark or thick borders | 1 px `line` |
| Em-dashes and jargon | Writing rules above |
| Breakage in small windows | Test at 960 px |
| Chatty agent filler and praise | State what was done and the result |

## Process note for agents

Run the `ui-craft` skill before building interface work (its recipes target the web, so apply its principles only) and review the view against this file before calling it done.
