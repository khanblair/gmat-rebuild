# UI registry

Every interface component. Check here before creating one.

## How to read an entry

Status: `planned`, `building`, `done`, `deprecated`. "Phase" is from [build-plan.md](build-plan.md). A component with no states listed is not done.

## Where components live

Our components: `crates/ui/src/components/`, one file each, unit tests beside them. Plot and 3D views: `crates/viz/`. Panels that assemble components: `crates/app-desktop/src/panels/`. Icons: `assets/icons/`.

## Used from GPUI Kit

Use these as they are, themed by tokens. Their props are in the [GPUI Kit docs](https://gpui-kit.com); do not repeat them here.

| Need | GPUI Kit component |
| --- | --- |
| Buttons, inputs, choices | `button`, `input`, `checkbox`, `radio`, `switch`, `combobox`, `slider` |
| Layout | `dock`, `resizable`, `sidebar`, `tab`, `title_bar`, `status_bar` |
| Data | `tree`, `table`, `virtual_list`, `list`, `description_list`, `chart`, `plot` |
| Overlays | `dialog`, `popover`, `menu`, `native_menu`, `tooltip`, `notification`, `command` |
| Feedback | `spinner`, `skeleton`, `progress`, `empty`, `alert`, `badge` |
| Chat | `message`, `message_scroller`, `bubble`, `attachment` |
| Code | the `input` code editor with `highlighter`, `diff` |

## Our components

### Shell and trees

| Name | Purpose | Props | States | Phase | Status |
| --- | --- | --- | --- | --- | --- |
| `RunToolbar` | Run, pause, stop, run status | run state, outcome | idle, queued, loading, running, paused, stopping, ended | P1 | building |
| `AppStatusBar` | Sync, mode, model, engine version | sync, mode, model, version | normal, warning | P1 | planned |
| `OutputTree` | Runs and their reports and plots | state with runs, selection | empty, loading, filled, error | P1 | building |
| `ResourceTree` | Resources by group | resources, selection | empty, filled, item-error | P3 | building |
| `MissionTree` | Command sequence | steps, selection, filters | empty, filled, running-step, item-error | P4 | building |

### Editor and messages

| Name | Purpose | Props | States | Phase | Status |
| --- | --- | --- | --- | --- | --- |
| `ScriptEditor` | GMAT script editing | text, diagnostics, completion source | synchronized, gui-modified, script-modified, unsynchronized, read-only | P1 | building |
| `DiffReview` | Show a change before or after it lands | before, after | pending, applied, refused | P1 | planned |
| `MessageList` | Engine messages by run | messages, filter | empty, streaming, filled | P1 | building |
| `render_progress` | Solver iterations of the current run, above the messages (a function in `app-desktop`) | progress view | filled, failed-status | P4 | building |
| `HelpPanel` | GMAT help page or search results, in an overlay opened from the toolbar, F1, or a resource or command panel | view state | loading, page, results, empty, not-installed, unknown-page, failed | P3 | building |
| `ReportViewer` | Report file as table | state with parsed text | loading, filled, too-large, missing | P1 | building |
| `render_message_header`, `sparkline` | Messages header with level filter, and the solver's miss by iteration (functions) | counts, values | empty, filled | UI | building |
| `panel_placeholder`, `panel_placeholder_with_actions` | An empty view that names the next step and offers it as buttons (functions) | icon, title, line, actions | with and without buttons | P1 | building |
| Settings screen | Settings dialog with ten pages: Appearance, Editor, Agent, Providers, Permissions, GMAT engine, Shortcuts, Data, Updates, About (in `app-desktop`) | page, saved settings | one per page | P1 | building |

### Resources and forms

| Name | Purpose | Props | States | Phase | Status |
| --- | --- | --- | --- | --- | --- |
| `ResourcePanel` | Property page for one resource, in collapsible field sections | type, fields, values | loading, clean, modified, invalid | P3 | building |
| `field_row` | Label, value, unit, error (a function, used by `ResourcePanel`) | field info, value | clean, modified, invalid, disabled | P3 | building |
| `resource_form_field`, `resource_labels` | A form row by kind of value, with GMAT script names (functions) | field info, value | clean, modified, invalid, read-only | UI | building |
| `EpochInput` | Epoch with time system | epoch, format | valid, invalid | P3 | planned |
| `StateInput` | Orbit state in a chosen element set | state, type, frame | valid, invalid, converting | P3 | planned |
| `CommandPanel` | Property page for one command | command, fields | clean, modified, invalid | P4 | building |
| `CommandSummaryView` | State after a command | state, frame | empty, loading, filled, error | P4 | building |

### Plots

| Name | Purpose | Props | States | Phase | Status |
| --- | --- | --- | --- | --- | --- |
| `OrbitPlotView` | 3D orbit view with table | rows, camera, body radius | empty, streaming, filled, error | P2 | building |
| `GroundTrackView` | Ground track map with table | rows, stations, map image | empty, streaming, filled, error | P2 | building |
| `XyPlotView` | XY plot with table view | plot id, series | empty, streaming, filled, error | P2 | building |
| `playback_chrome` | Replay controls in the orbit and ground views | playback, focus | stopped, playing, paused | P2 | building |
| `DynamicDataView` | Dynamic data display grid | size, cells, limits | empty, streaming, filled, error | P2 | building |
| `run_record_view` | One run's record: burns, goals, engine and files | record | converged, not converged, failed | UI | building |
| `output_plots` | A tab for each plot of a run, side by side when wide | plots | one, split | UI | building |

### Agent and safety

| Name | Purpose | Props | States | Phase | Status |
| --- | --- | --- | --- | --- | --- |
| `AgentPanel` | Conversation with the agent | session | no provider key, empty, streaming, awaiting-approval, stopped, error | P1 | building |
| `composer::render_composer` | The chat box: text of 1 to 8 lines, mode, model and effort, a round Send or Stop (a function) | input, menus, running | idle, blank, running | P1 | building |
| `ModelMenu` | Pick a provider that has a key, open provider settings, see tokens used | providers, selected, model, token line | no key, chosen | P1 | building |
| `agent_markdown` | Formatted agent answers. No image loads, and a link asks before it opens (a function) | text, link callback | text, link prompt | P1 | building |
| `ToolCallRow` | One action the agent took | action, target, result | running, done, failed, refused | P1 | building |
| `ApprovalCard` | Ask for permission | action, files, diff, risk | pending, allowed, refused | P1 | building |
| `approval_view`, `diff_fold`, `diff_row` | The card's drawing, and a diff folded to the changed lines with "Show whole file" | diff | folded, whole file, long | UI | building |
| `agent_panel_header`, `agent_panel_empty`, `agent_panel_notes` | Header, empty and connect states, error and stopped notes | panel state | working, waiting, no key, error, stopped | UI | building |
| `QuestionCard` | A question from the agent with choices and a typed answer | question, options | open, answered, expired | P1 | building |
| `RunOutcomeBadge` | Outcome with icon and word | outcome, detail | one per outcome | P1 | building |
| `ModeMenu` | Choose permission mode, and open the saved rules in Settings | mode | read-only, ask, auto, plan, bypass | P1 | building |
| `ThinkingMenu` | Choose how hard the model thinks | effort, note | default, low, medium, high, no control | P1 | building |
| `ThinkingRow` | Reasoning the model streamed, collapsed | text | collapsed, expanded, truncated | P1 | building |
| `PlanCard` | The agent's plan with Keep planning and Approve plan | plan text, status | waiting, approved, kept planning, expired | P1 | building |
| `render_session_allowance_list` | What was allowed for the session, each with Remove | rows | empty (hidden), filled | P1 | building |
| `render_permission_rules` | Saved rule per action: refuse, ask, allow or none | rows, problem text | filled, broken file | P1 | building |
| `ProviderSettings` | Keys, models and the connection test, in that order | providers | empty, saving, testing, ready, error; model list: no key, loading, failed with Retry, no match, listed, typed id | P1 | building |

## Icons

Fixed icon per resource group and per outcome, from Lucide; chosen names are recorded here when the component lands.

| Use | Icon |
| --- | --- |
| Completed | `CircleCheck` |
| Unverified | `CircleQuestionMark` |
| Not converged | `TriangleAlert` |
| Load error, run error | `CircleX` |
| Stopped | `Square` |
| Report or other file | `FileText` |
| Plot file | `Activity` |
| Error, warning, information message | `CircleX`, `TriangleAlert`, `Info` |
| Provider settings, remove key | `Settings`, `Trash` |
| Provider empty, saving or testing, ready, error | `CircleDashed`, `Activity`, `CircleCheck`, `CircleX` |
| Resource groups: Spacecraft, Formations, Ground Station, Hardware | `Satellite`, `Users`, `RadioTower`, `Cpu` |
| Burns, Propagators, SolarSystem, Solvers, Output | `Flame`, `Orbit`, `Sun`, `Calculator`, `ChartLine` |
| Interfaces, Variables, Coordinate Systems, Event Locators, Functions | `Plug`, `Variable`, `Axis3d`, `Crosshair`, `SquareFunction` |
| Add, clone, rename, delete | `Plus`, `Copy`, `Pencil`, `Trash` |

## Rules for changing entries

- Check this registry before creating a component; reuse or extend.
- Add or remove the entry in the same change as the component.
- A renamed or changed prop is breaking: update every use and note it in [progress-tracker.md](progress-tracker.md).
- Mark `deprecated` for one phase before deleting, and name the replacement.
