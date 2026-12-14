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
The first process on a machine takes the default, 9770; a second
concurrent process (a second agent session, a second editor) must
take its own port, or it fails to start with
`cannot bind 127.0.0.1:9770: Address already in use`.

Set the port per process, either way:

- Argument (wins when both are set): `tackle --port 9771`
  (the `--port=9771` form works too)
- Environment: `TACKLE_PORT=9771 tackle`

The port must be unprivileged (1024 or above). An invalid value —
or any unrecognized argument — stops startup with an error naming
the offending value; nothing falls back silently. The port a
process actually bound is published in its capability file
(`<state dir>/capability/editor.json`), which is how the editor
side finds it.

## License

This repository is licensed under the Apache License, Version 2.0. See [LICENSE](LICENSE) for the full text.
