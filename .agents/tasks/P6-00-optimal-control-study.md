# P6 study: optimal control with IPOPT

Worker: Haiku. Read only: change no file.

## Goal

Version 1 must include optimal control with no private part. IPOPT 3.14 is installed with Homebrew. Study what it
takes and report a plan:

- where CSALT, the EMTG optimal control parts and the optimal control samples live under `third_party/gmat`, and
  which of them `scripts/build-engine` builds today;
- the exact classes CSALT uses to call SNOPT, so an IPOPT backend can replace them (methods, data layout of
  bounds, Jacobian sparsity, options, return codes);
- whether the GMAT script interface for optimal control (the resources the 9 samples use) is in the source or only
  in NASA's closed plugin, and what our own plugin has to define;
- the build changes, the test problems that prove it, the size of each part in lines (estimate), and a split into
  tasks of at most about 400 lines each, in order, with what each one proves.

Give file paths and line numbers. Say clearly what you could not find. Never state a guess as a fact.

## Rules for this run

Commands you may run: `rg`, `ls`, `cat`, `wc -l`, `brew list ipopt`. No pipes or chained commands. Never open
`.env`. Report at most about 200 lines.
