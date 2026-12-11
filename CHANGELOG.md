# Changelog
## Unreleased

- Fleet shape cure (2026-12-11): agent card invocation now names the installed member `/opt/tackle/bin/tackle` (was `~/.local/bin/tackle`); fleet `rust-toolchain.toml` pin added (nightly-2026-10-30). No code change.

## 0.5.0 — 2026-12-09

- MCP Apps surface (SEP-1865, fleet rollout Tranche 6): the server advertises the `io.modelcontextprotocol/ui` extension (`mimeTypes: ["text/html;profile=mcp-app"]`) and serves one App resource, `ui://tackle/scene-view` — the connected Unity Editor's scene hierarchy, editor state, project info and console rendered as a single self-contained HTML page from a live snapshot taken at read time (CSP: no external origins, no host permissions). `tackle_scene_hierarchy`'s tool definition carries the `_meta.ui.resourceUri` link; every tool's text result is byte-identical with or without the extension (proven by the two-session protocol proof in tests/apps.rs). Additive only: no existing tool, resource or result changed shape. The era guard now shape-validates `resources/read` (a missing or non-string `uri` is refused at the guard with −32602, `resources/read requires a uri`), per the gunsmith pilot's guard pattern.

## 0.4.1 — 2026-11-27

- crates.io README fix: the 0.4.0 publish's registry metadata carried the README filename instead of its content, so crates.io rendered the literal text "README.md" and the MCP Registry ownership check could not find the `mcp-name:` marker. This patch re-publishes with the README content carried correctly. No code or tool-surface change.

## 0.4.0 — 2026-11-27

- First publication to the MCP Registry as `ai.qompass/tackle` (Registry onboarding scoped by the release sweep record, ~/workspace/release-sweep-20261127/RECORD.md, held item 7). server.json aligned to the crate version (0.4.0, cargo package `tackle-mcp`, stdio).
- This changelog begins at 0.4.0; earlier history lives in REPORT.md, REPORT-U1.md and CHECKLIST.md.
- No tool-surface or behaviour change from 0.3.2.
