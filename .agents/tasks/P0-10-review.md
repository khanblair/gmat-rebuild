# Review P0-10: engine host plots, pause and stop

Worker: agy. Read only: change no file.

Review `engine-host/protocol.cpp`, `protocol.hpp`, `host.cpp`, `host.hpp`, `plot_receiver.cpp`, `plot_receiver.hpp`, `message_receiver.cpp` and `main.cpp` for real bugs: data races, deadlocks, hangs, lost or reordered frames, use after free, wrong run status (a failed targeter must never read as success), file writes outside the run folder, and handling of bad input on the socket. `engine-host/PROTOCOL.md` says what the frames should do. The NASA headers are in `third_party/gmat/src`.

For each finding give the file and line, the exact sequence that triggers it, and what the caller sees. Say how sure you are. Leave out style points.

Shell commands allowed: `ls`, `cat`, `grep`, `rg`. No pipes or chained commands. Never open `.env`.
