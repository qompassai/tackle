# CLAUDE.md — Qompass/tackle

`AGENTS.md` in this repo is the primary instruction file — the
U1 read core / U2 write core split, the loopback bridge, and the
build rules all live there. Read it first, together with the
`.ai/` current-work record at session start. This file only adds
Claude Code notes specific to tackle.

## Claude Code notes

- Tackle's behaviour only exists with a live editor on the other
  end of `ws://127.0.0.1:9770/editor`. In a Claude Code session
  with no editor connected, limit verification to the server side
  (build, tests, protocol handling) and say plainly that the
  editor round-trip was not exercised.
- New editor capabilities go through `docs/capabilities.md`:
  check there before assuming a scene/object operation exists,
  and record additions there rather than only in code.
- The Unity package under `unity/` and the Rust server evolve
  together; a protocol change on one side without the other is
  an incomplete change, even if each side builds alone.
