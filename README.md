# tackle

mcp-name: ai.qompass/tackle

Tackle — live game-editor broker as an MCP stdio server (U1 read core,
U2 write core). Tackle brokers a running game editor to MCP clients:
the editor-side package connects to the server's local bridge
(`ws://127.0.0.1:9770/editor`), and the server exposes the editor's
scene and objects to agents over stdio through the Model Context
Protocol — read tools in the U1 core, write tools in the U2 core.

The binary is named `tackle`. Published on the MCP Registry as
`ai.qompass/tackle`.

## Running more than one session

Every tackle process binds its editor bridge on one loopback port.
The configured port (9770 by default) is tried first; when it is
already in use — a second agent session is the usual reason — the
process binds an ephemeral port instead and logs the substitution
(`127.0.0.1:9770 is already in use; bound ephemeral port N instead`),
so concurrent sessions all stay up. The port a process actually
bound is published in its capability file
(`<state dir>/capability/editor.json`), which is how the editor
side finds it: the editor follows the file, not a fixed port.

Processes that share a state directory share that file, so an
editor attaches to the most recently started process. Give each
process its own `TACKLE_STATE_DIR` when two editors must stay
attached to two different processes at once.

Set the port per process, either way:

- Argument (wins when both are set): `tackle --port 9771`
  (the `--port=9771` form works too)
- Environment: `TACKLE_PORT=9771 tackle`

The port must be unprivileged (1024 or above). An invalid value —
or any unrecognized argument — stops startup with an error naming
the offending value; configuration never falls back silently (the
in-use fallback above is a bind behaviour, not a config one, and
it is always logged).

## License

This repository is licensed under the Apache License, Version 2.0. See [LICENSE](LICENSE) for the full text.
