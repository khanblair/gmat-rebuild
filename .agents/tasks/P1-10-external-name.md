# P1-10: name the external force model's Python function in the pre-run check

Worker: Codex.

## Goal

`sh scripts/test-engine-host build/engine` fails: "external force model call was not listed". The
engine is now built with the Python and external force model plugins, so
`tests/fixtures/check-external-force.script` loads. The check reports the call with name `unknown`
("the function name was not exposed"), plus an `external-call` risk. The mission sets
`ExternalFM.DerivativesFunction = 'GetDerivatives'` and `ExternalFM.External = '<module>'`.

Make the check report the function name (and the module, if the existing Python call entries do).
Never drop a finding: when the name cannot be read, it stays `unknown` with its reason. The run
must still be classed `external`. Also look at the second `unknown` entry, "ExternalForceModel
requires Python plugin": say whether it is right when the plugin is loaded, and fix it if not.

## Files you may edit

- `engine-host/check*.cpp` and `engine-host/check*.hpp`
- `scripts/engine_host_tests/checks.py`, only to add assertions, never to weaken one

## Run nothing

Another worker is building right now. Do not run any build or test command. Read the code and the
GMAT headers under `third_party/` (read only) and make the change carefully; the lead builds and
runs it afterwards. Keep every source file under 500 lines and every function under 60 lines.

## Done when

- The check output for the fixture lists `GetDerivatives` under `python_calls` (verified later by
  the lead).
