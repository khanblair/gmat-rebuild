# Engine host protocol

The host receives an already connected Unix `socketpair` file descriptor. It
does not open a socket or create a socket file. Every frame has this layout:

```text
uint32 little-endian length  (one type byte plus payload bytes)
uint8  type
bytes  payload
```

Control frames use type `16` and a UTF-8 JSON object payload. The supported
actions are `{"action":"run"}` and `{"action":"stop"}`. The host runs the
script supplied on its command line once. A closed socket asks the host to
stop and then makes it exit.

Host frames use JSON payloads unless noted otherwise:

| Type | Name | Payload |
| --- | --- | --- |
| 1 | `ready` | `{ "version": "R2026a" }` |
| 2 | `log` | `{ "text": "..." }` |
| 3 | `load-error` | `{ "message": "...", "lines": [12] }` |
| 4 | `run-state` | `{ "state": "loading\|running" }` |
| 5 | `solver-result` | `{ "name": "DC1", "status": "converged\|not-converged", "source": "engine-status\|engine-object\|message-history" }` |
| 6 | `end` | `{ "status": "completed\|load-error\|run-error\|stopped", "engine_status": 1 }` |

Plot frames and pause/resume actions are intentionally reserved for the second
half of the spike. Payload strings use JSON escaping. The frame length is
bounded to 16 MiB by the host.

If the reader is slow, the host may drop `log` frames. `GmatLog.txt` in the
caller output folder keeps the full log. A failed solve marks every solver in
that run `not-converged`, since GMAT's failure messages do not identify which
solver produced them.
