# P6-01: CSALT on IPOPT, without SNOPT

Worker: Haiku.

## Goal

NASA's CSALT library (Apache 2.0, `third_party/gmat/src/csalt`) builds **unchanged** with our own stand-in for
the two SNOPT headers it includes, `snopt.h` and `snoptProblem.hpp`, whose `snoptProblemA` class solves with
IPOPT. CSALT reaches SNOPT only through that class, so `Trajectory.cpp`, `SnoptOptimizer.cpp` and
`SNOPTFunctionWrapper.cpp` compile as they are and keep NASA's scaling. Ignore `IpoptOptimizer.cpp` and
`util/IPOPTWrapper.cpp` (an unfinished stub).

Write the headers from how CSALT calls them. SNOPT is private: never copy or imitate its real header text,
only declare the names CSALT uses.

## Read first

`executive/SnoptOptimizer.{hpp,cpp}`, `util/SNOPTFunctionWrapper.{hpp,cpp}`, `executive/Trajectory.cpp` around
lines 310-340 and 1850-1900, `csalt/CMakeLists.txt`, `scripts/build-engine` and `scripts/build-engine-host`
(compiler flags, how our code links the built GMAT libraries), and IPOPT's `IpTNLP.hpp` and
`IpIpoptApplication.hpp` under `/opt/homebrew/Cellar/ipopt/`.

## Must hold

- Every method CSALT calls on `Problem`, and `SNOPT_INTEGER`, `SNOPT_DOUBLE`, the user function and the stop
  callback signatures.
- The objective is row 1 of `F`: entries with `iGfun == 1` form the objective gradient, the rest the constraint
  Jacobian. Indices are 1-based. The linear part is empty; refuse the solve if it is not.
- `setUserR(this, 500)` passes an object pointer in disguise: keep the pointer and hand it back, never copy.
- No Hessian is supplied: `hessian_approximation` is `limited-memory`.
- IPOPT asks for f, g and the gradients separately: evaluate once per point and cache.
- A user `Status = -2` or the stop callback ends the solve as a user stop.
- Return the SNOPT style codes that `SnoptOptimizer.cpp` (about lines 470-505) and `Trajectory.cpp` (about line
  1854) read. An infeasible or failed solve must never return 1 to 9.
- Fill the multipliers `xmul` and `Fmul`, and get the sign convention right (state what you assumed).
- Map the tolerances and iteration limits CSALT sets; ignore the SNOPT-only options without failing. Put IPOPT's
  output in the file CSALT names.
- Build: our own `engine-optimal/CMakeLists.txt` compiles NASA's CSALT sources (the list in
  `csalt/CMakeLists.txt`) with our include folder, links the GMAT libraries already built under `build/engine`,
  and takes IPOPT from `IPOPT_ROOT` (default the Homebrew prefix). Same language standard and macOS 14.5 target as
  the engine. Nothing under `third_party/` changes.
- First proof: NASA's brachistochrone driver (`application/samples/CSALT/1-Brachistochrone`) builds against this
  library and its final time matches the analytic cycloid answer within a tolerance you state and justify.
  Plus a tiny two variable problem with a known minimum that tests the class on its own, and one infeasible
  problem that must report failure.

## Files you may edit

`engine-optimal/` (new), `scripts/build-optimal` (new), `scripts/test-optimal` (new). Nothing else.

## Rules for this run

Do not run cmake, make, compilers or cargo: the lead builds and sends you the errors. Commands you may run:
`rg`, `ls`, `cat`, `wc -l`, `sh -n`. No pipes or chained commands. 500 lines a file, 60 lines and 5 arguments a
function where you can (CSALT's own signatures excepted). Simple English, no em-dashes or emoji. In your report
also name the licences of IPOPT and MUMPS as their files state them. End with the report format in AGENTS.md.
