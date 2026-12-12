# Capability doc — tackle

- **Server:** tackle 0.5.0 (`ai.qompass/tackle`)
- **Implementation:** rmcp
- **Protocol era:** 2026-07-28
- **Transport:** stdio
- **Surface of record:**
  - The installed server at `/opt/tackle/bin/tackle` (invocation per `/opt/tackle/specs/agent-card.json`: no args, stdio)
  - This repo's source at `main` (`69fa6bf` — the MCP Apps branch is merged into main, so the installed 0.5.0 surface is reproducible from this tree; no divergence)
- **Evidence rule:** every claim below traces to a live probe of the installed server (2026-12-11) or to source in this tree — file and line named where it matters.
  - The probe ran with **no Unity Editor connected**: list/discover surfaces answer in full, and the read tools' empty-state behaviour (`no editor connected`) was captured as evidence. No mutation tool was ever called.
- **Scope:** this doc is descriptive and prescriptive only; it changes no code.

---

## Format spec — the fixed section set for every fleet capability doc

- Every fleet MCP server carries one capability doc in its repo's docs, following this exact section set, in this order:
  - **0. Header**
    - Server name, version, registry name, implementation, protocol era, transport
    - The surface of record (installed binary / card / specs) and the date of the probe the doc rests on
    - Example:
    ```markdown
    # Capability doc — tackle

    - **Server:** tackle 0.5.0 (`ai.qompass/tackle`)
    - **Implementation:** rmcp
    - **Protocol era:** 2026-07-28
    - **Transport:** stdio
    - **Surface of record:** the installed server at `/opt/tackle/bin/tackle` (probe date 2026-12-11)
    ```
  - **1. Instructions**
    - The server's `instructions` string, drafted to the surveyed pattern (see the fleet instructions survey)
    - First line ≤ 250 chars carrying the key rule (some clients show only the first 250 chars of a deferred server's first line)
    - Call rules paired with skip rules
    - Failure behaviour stated
    - Total ≤ 2,048 chars (the known client truncation ceiling)
    - The doc prints the string verbatim and its two counts
    - Example (excerpt — the string as entered, first and last lines shown):
    ```json
    "instructions": "tackle brokers one live Unity Editor over a loopback bridge: read before you write — inspect with the six read tools first, and never mutate a scene you have not just read.\n…\nIf a call fails with `no editor connected`, stop and report it: no editor session is live and retrying cannot help until one connects."
    ```
  - **2. Capability declarations**
    - Field by field, alphabetical (completions, experimental, extensions, logging, prompts, resources, tools)
    - Current declaration (from a live discover/probe or the code)
    - Recommended declaration
    - The behaviour that backs it — or why it stays undeclared
    - No recommended declaration without the behaviour that backs it
    - Example (one field, entered as tackle enters it):
    ```json
    "resources": {}
    ```
    - Example (the field's doc entry):
    ```markdown
    - **Current:** declared `{}`
    - **Recommended:** keep `{}`
    - **Why:** `resources/list` returns five proxied `tackle://editor/*` JSON resources plus the Apps view; no `subscribe` (no update notifications exist) and no `listChanged` (the list is static per build).
    ```
  - **3. Per-tool annotations**
    - A table over *every* tool from a live `tools/list`
    - The four hints (readOnly, destructive, idempotent, openWorld)
    - Current value (or "unset → spec default") and recommended value
    - Each justified by what the tool does in code
    - The meaning of each hint, with its spec citation
    - Example (one tool's row, and the profile it comes from):
    ```markdown
    | tackle_gameobject_delete | unset → F | T | T | F | Deletes a GameObject and its children by path; undo-grouped, so tackle_undo restores it — destructive T is the tool's own declaration in tools.json. |
    ```
    ```json
    "annotations": { "destructiveHint": true, "idempotentHint": true, "openWorldHint": false }
    ```
  - **4. Completions candidates**
    - Which prompt arguments / resource-template variables should complete, and from which server-held set
    - If no surface exists where completions apply, the doc says so plainly, with the evidence
    - Example (the exchange a candidate would serve):
    ```json
    → { "method": "completion/complete",
        "params": {
          "ref": { "type": "ref/prompt", "name": "recall" },
          "argument": { "name": "note", "value": "dec" } } }

    ← { "result": { "completion": {
          "values": ["decisions.md", "december-walk.md"],
          "total": 2, "hasMore": false } } }
    ```
    - Example (the no-surface verdict, as tackle's doc states it):
    ```markdown
    - **Verdict: none.** Live probes return `-32601` for `prompts/list` and `resources/templates/list`, and all six resources are fixed URIs with no template variables — there is no argument surface a `completion/complete` handler could serve.
    ```
  - **5. Structured-output candidates**
    - Which tools should declare `outputSchema` and return `structuredContent` (schema shape sketched for the top candidates)
    - Which stay text, and why
    - Example (one candidate's declaration):
    ```json
    "outputSchema": { "type": "object", "properties": { "isPlaying": { "type": "boolean" }, "isCompiling": { "type": "boolean" } }, "required": ["isPlaying", "isCompiling"] }
    ```
  - **6. Gaps summary**
    - The delta between current and recommended, ordered by value
    - The implementation backlog this doc creates
    - Example (one gap entry):
    ```markdown
    - **1. `instructions` is one 685-char line.**
      - A client showing only the first 250 chars never reaches the idempotency-key rule — the one rule a write caller must not miss.
      - Fix: replace the string in `get_info` with the §1 draft. One string, no surface change.
    ```

---

## 1. Instructions

- **Current state: present, but mis-shaped.**
  - A live `server/discover` against the installed server returns an `instructions` string of **685 chars on a single line**.
  - In source, `get_info` (`src/server.rs:349`) sets it; the wording is good — it covers the read core, the write core, and the full idempotency-key contract.
  - The defects are shape, not content:
    - One line of 685 chars: a client showing only the first 250 chars of a deferred server's first line cuts off mid–write-core ("…twelve write tools — undo-grouped GameObject, comp…") and **never reaches the idempotency-key rule**, which starts at ~char 390.
    - No skip rule: nothing says when *not* to call tackle.
    - No failure behaviour for the server's most common failure: `no editor connected` is never mentioned.
- **Counts (recommended string):** 1,389 chars total; first line 172 chars.
- **Cite:** [MCP schema — `instructions` on the discover/initialize result](https://modelcontextprotocol.io/specification/2026-07-28/schema)
- **What you enter:**

```json
"instructions": "tackle brokers one live Unity Editor over a loopback bridge: read before you write — inspect with the six read tools first, and never mutate a scene you have not just read.\ntackle is the fleet's Unity editor bridge. Six read-only tools (tackle_editor_state, tackle_scene_hierarchy, tackle_project_info, tackle_console, tackle_selection, tackle_gameobject_properties) and five tackle://editor/* resources proxy to one authenticated editor session over a loopback WebSocket; twelve write tools mutate GameObjects, components and prefabs, create and patch C# scripts under Assets/, apply atomic batches, save the scene, and undo/redo — every write undo-grouped.\nCall tackle only for work on the connected Unity project; if no Unity editor work is in scope, do not call tackle at all.\nEvery write tool requires an idempotency_key (1..=128 chars, [A-Za-z0-9._:-]): a retry with the same key and the same other arguments replays the original result without re-applying the mutation; the same key with different arguments is refused; failed calls are not recorded and may be retried under the same key.\nIf a call fails with `no editor connected`, stop and report it: no editor session is live and retrying cannot help until one connects. Never invent hierarchy paths, component type names or prefab paths — take them exactly as tackle_scene_hierarchy and tackle_gameobject_properties return them."
```

- **Drafting notes** — what the redraft changes, each forced by the live surface:
  - The current string's idempotency paragraph is carried over **verbatim** — it is exact (and matches `src/idempotency.rs`); only its position changes, from past the truncation window to its own line.
  - The skip rule and the `no editor connected` failure rule are new; both name behaviour verified live in this probe (the read tools return `no editor connected` as an `isError` text result when no session is live).
  - The "never invent paths" rule is new: every write tool addresses objects by hierarchy path, and the paths exist only in read output.
- **DRAFT ONLY:** the string above is a recommendation in this doc; no code is changed by it.

## 2. Capability declarations

- **Source:** the live `server/discover` result (installed server, 2026-12-11).
- **Current declarations, as returned:**

```json
"capabilities": {
  "extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } },
  "resources": {},
  "tools": {}
}
```

- **Net:**
  - The declared set is honest: every declaration is backed by a live-verified behaviour below.
  - The capability-class gaps are behavioural, not declarative: the mis-shaped `instructions` (§1) and the `-32601` answers to `prompts/list` / `resources/templates/list` (§6).

### completions

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - No surface exists for completions to attach to: live `prompts/list` and `resources/templates/list` both answer `-32601` (method not supported), and all six resources are fixed URIs with no template variables (see §4).
  - Declaring it would promise a handler with nothing to complete.
- **Cite:** [MCP — Completion](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/completion)
- **What you enter** (only if a surface existed — tackle enters nothing):

```json
"completions": {}
```

### experimental

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server offers no experimental, non-standard capability.
  - Everything it does is in the era's core surface or the one declared extension.
- **Cite:** [MCP schema — `experimental` capability map](https://modelcontextprotocol.io/specification/2026-07-28/schema)
- **What you enter** (tackle enters nothing):

```json
"experimental": {}
```

### extensions

- **Current:** `io.modelcontextprotocol/ui` with `mimeTypes: ["text/html;profile=mcp-app"]`
- **Recommended:** keep, unchanged
- **Why:**
  - Backed in code: `src/app.rs` serves the scene view as the `ui://tackle/scene-view` resource, rendered at read time from a live editor snapshot.
  - `tackle_scene_hierarchy`'s tool definition carries the `_meta.ui.resourceUri` link (set in `build_tools`, `src/server.rs`).
  - Verified live: the resource is in `resources/list` with the Apps `_meta.ui` block, and the link is on the tool.
- **Cite:** [MCP — Extensions overview](https://modelcontextprotocol.io/extensions/overview)
- **What you enter:**

```json
"extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } }
```

### logging

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server emits no `notifications/message`; its diagnostics go to stderr (the probe captured its startup and per-call log lines there).
  - Logging is also deprecated in the 2026-07-28 era.
  - Nothing to declare.
- **Cite:** [MCP — Logging](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/logging)
- **What you enter** (tackle enters nothing):

```json
"logging": {}
```

### prompts

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server defines no prompts, and its guidance to callers belongs in `instructions` (§1), not in prompt templates it does not have.
  - Behavioural wart, recorded in §6: live `prompts/list` answers `-32601` ("method not supported by tackle: prompts/list") instead of an empty list — the declaration is honest, the probe answer is not the fleet's empty-list shape.
- **Cite:** [MCP — Prompts](https://modelcontextprotocol.io/specification/2026-07-28/server/prompts)
- **What you enter** (tackle enters nothing):

```json
"prompts": { "listChanged": false }
```

### resources

- **Current:** declared `{}`
- **Recommended:** keep `{}`
- **Why:**
  - Backed, and this is the declaration that makes tackle unusual in the fleet: the five editor resources are **real proxied resources**, not stubs.
    - `tackle://editor/state` — editor state (same data as `tackle_editor_state`)
    - `tackle://editor/scene-hierarchy` — active scene hierarchy, first page at the default ceiling (same data as `tackle_scene_hierarchy` with no arguments)
    - `tackle://editor/project-info` — project identity, build target and build scenes (same data as `tackle_project_info`)
    - `tackle://editor/console` — newest 100 console entries (same data as `tackle_console` with no arguments)
    - `tackle://editor/selection` — current selection (same data as `tackle_selection`)
  - In source: the `RESOURCES` const in `src/server.rs` maps each URI to its bridge command; `read_resource` proxies the command to the connected editor and returns its JSON. The sixth listed resource, `ui://tackle/scene-view`, is the Apps view (see extensions above).
  - Verified live with no editor connected: `resources/list` returns all six; `resources/read` on `tackle://editor/state` answers `-32603` `no editor connected` — the proxy is live, the editor is not.
  - No `subscribe` — no resource-update notifications exist; a client re-reads for fresh state.
  - No `listChanged` — the list is static per build; both flags correctly absent.
- **Cite:** [MCP — Resources](https://modelcontextprotocol.io/specification/2026-07-28/server/resources)
- **What you enter:**

```json
"resources": {}
```

### tools

- **Current:** declared `{}`
- **Recommended:** keep `{}`
- **Why:**
  - Backed: 18 tools served from compiled-in definitions (`src/tools.json`, parsed by `build_tools` in `src/server.rs`).
  - No `listChanged` — the tool list cannot change within a build, so the flag's absence is accurate.
- **Cite:** [MCP — Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- **What you enter:**

```json
"tools": {}
```

## 3. Per-tool annotations

- **Source:** live `tools/list` against the installed server — **18 tools** (6 read, 12 write).
- **In source:** annotations are declared per tool in `src/tools.json` and copied onto the served tools by `build_tools` (`src/server.rs`); there are no blanket profiles.
- **The pattern as served:**
  - Every tool sets `openWorldHint: false` — correct for all 18 (see below).
  - Reads set `readOnlyHint: true` only; `destructiveHint` and `idempotentHint` are unset.
  - Writes set `idempotentHint: true` only, plus `destructiveHint: true` on exactly three tools (`tackle_batch_execute`, `tackle_component_remove`, `tackle_gameobject_delete`); `readOnlyHint` is unset on all writes.
  - **No tool declares all four hints** — the gaps are completed from spec defaults in the tables, and §6 gap 2 is the fix.
- **Cite:** [MCP — Tools (annotations)](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- **What you enter — the read profile as served today** (example: `tackle_editor_state`):

```json
"annotations": { "readOnlyHint": true, "openWorldHint": false }
```

- **What you enter — the destructive-write profile as served today** (example: `tackle_gameobject_delete`):

```json
"annotations": { "destructiveHint": true, "idempotentHint": true, "openWorldHint": false }
```

- **What you enter — the completed write profile the §6 gap-2 fix adds** (example: `tackle_gameobject_create`, additive):

```json
"annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
```

- **What each hint means** (spec wording, [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)):
  - **`readOnlyHint`** — if true, the tool does not modify its environment.
    - Default when omitted: **false**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`destructiveHint`** — if true, the tool may perform destructive updates to its environment; if false, the tool performs only additive updates.
    - Meaningful only when `readOnlyHint` is false.
    - Default when omitted: **true**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`idempotentHint`** — if true, calling the tool repeatedly with the same arguments will have no additional effect on its environment.
    - Meaningful only when `readOnlyHint` is false.
    - Default when omitted: **false**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`openWorldHint`** — if true, the tool may interact with an "open world" of external entities; if false, the tool's domain of interaction is closed.
    - The schema's own example: the world of a web search tool is open, whereas that of a memory tool is not.
    - Default when omitted: **true**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **Standing caveat (the schema's own note):** all annotation properties are *hints* — they are not guaranteed to faithfully describe tool behaviour, and clients should never make tool-use decisions based on annotations received from untrusted servers.
    - Cite: [MCP — Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

### Reads

- **Verdict:** the served values are correct; the recommendation is only to *complete* the profile — set `destructiveHint: false` and `idempotentHint: true` explicitly so no client has to reason from defaults.
  - Strictly, both hints are meaningless when `readOnlyHint` is true, so this is completeness, not correctness — the fleet's other servers set all four.
- **Why the served profile is right:** each read proxies one query to the connected editor and changes nothing — no scene state, no files, no queue entries.

| Tool | readOnly | destructive | idempotent | openWorld | Justification (from the tool definitions) |
|---|---|---|---|---|---|
| tackle_console | T | unset → **F** | unset → **T** | F | Reads console entries newest-first (message, file, line, LogEntry mode, identifier); pure query over editor state. |
| tackle_editor_state | T | unset → **F** | unset → **T** | F | Reads Unity version, project/scene identity, isPlaying/isCompiling, queue depth. |
| tackle_gameobject_properties | T | unset → **F** | unset → **T** | F | Reads one GameObject by hierarchy path: flags, tag, layer, transforms, component names, child count. |
| tackle_project_info | T | unset → **F** | unset → **T** | F | Reads project identity, versions, build target, build scenes with enabled flags. |
| tackle_scene_hierarchy | T | unset → **F** | unset → **T** | F | Reads the active scene hierarchy, paginated (offset/limit, totalCount and truncation reported). Also carries the `_meta.ui` scene-view link — not an annotation concern. |
| tackle_selection | T | unset → **F** | unset → **T** | F | Reads the current editor selection; changes no selection state. |

### Writes

- **Verdict:** `idempotentHint: true` is **correct and load-bearing on all twelve** — it is backed by mechanism, not optimism: every write requires an `idempotency_key`, and the server's idempotency store (`src/idempotency.rs`) replays the original result for a same-key/same-arguments retry without re-applying the mutation.
- **The finding is `destructiveHint`:** only three writes declare it; the other nine inherit the spec default **true**. For five of the nine that default is the truth (they overwrite or reverse state — keep, but say it explicitly). For four it is **wrong**: they are additive-only, and a client reading defaults-plus-hints cannot tell them from the deletes.
- `readOnlyHint` is unset on all writes → spec default **false**, which is correct; the recommendation is to set it explicitly, as the fleet pattern does.

| Tool | readOnly | destructive | idempotent | openWorld | Justification |
|---|---|---|---|---|---|
| tackle_batch_execute | unset → F | T | T | F | Applies 1..=32 writes as one undo group, first failure rolls back; members include delete and component-remove, so destructive T is exact. Keep. |
| tackle_component_add | unset → F | unset → **F** | T | F | Additive only: adds one component to a GameObject; removes and overwrites nothing. The spec default (T) misdescribes it. |
| tackle_component_remove | unset → F | T | T | F | Removes the first component of a type (Transform excepted) — a deletion, undo-grouped. Keep. |
| tackle_gameobject_create | unset → F | unset → **F** | T | F | Additive only: creates a new GameObject, optionally under a parent. The spec default (T) misdescribes it. |
| tackle_gameobject_delete | unset → F | T | T | F | Deletes a GameObject and its children by path; undo restores it, but the call itself is the surface's clearest destructive write. Keep. |
| tackle_gameobject_modify | unset → F | unset → **T** | T | F | Overwrites fields in place — name, tag, layer, local transform — which is the spec's destructive class (overwriting vs additive-only). Make the default explicit. |
| tackle_prefab_instantiate | unset → F | unset → **F** | T | F | Additive only: instantiates a prefab asset into the scene; the asset itself is untouched. The spec default (T) misdescribes it. |
| tackle_redo | unset → F | unset → **T** | T | F | Re-applies the last undone step — including re-applying a delete or an overwrite. Make the default explicit. |
| tackle_scene_save | unset → F | unset → **T** | T | F | Overwrites the scene file at its existing path on disk — and unlike every other write, a save is **not** reversed by tackle_undo. Make the default explicit. (A never-saved scene is refused; tackle never invents a path.) |
| tackle_script_create | unset → F | unset → **F** | T | F | Additive only: creates a C# script under Assets/ and refuses if it already exists ("must not exist"), then recompiles and reports diagnostics. The spec default (T) misdescribes it. |
| tackle_script_patch | unset → F | unset → **T** | T | F | Overwrites file content in place (exact-once old_text → new_text replacement under Assets/), then recompiles. Make the default explicit. |
| tackle_undo | unset → F | unset → **T** | T | F | Reverses the most recent undo step: undoing a create **deletes** the created object from the scene, so the call can itself destroy scene state. Make the default explicit. |

- **openWorld F is correct for all 18:** tackle's domain is closed by construction — one authenticated editor session over a loopback WebSocket (`ws://127.0.0.1:9770/editor`), plus a bounded filesystem surface under the project's `Assets/` for the two script tools. No external or open set of entities is reachable.

## 4. Completions candidates

- **Verdict: none — plainly, with the evidence.**
- **Why:**
  - Completions attach to prompt arguments and resource-template variables.
  - Live probes of the installed server answer `prompts/list` and `resources/templates/list` with `-32601` ("method not supported by tackle") — there are no prompts and no resource templates.
  - All six resources are fixed URIs (`tackle://editor/*`, `ui://tackle/scene-view`) with no template variables.
  - There is no argument surface a `completion/complete` handler could serve, so the `completions` capability stays undeclared (§2).
- **The near-miss worth recording:**
  - The write tools' `path` arguments are chosen from a server-held set in spirit — the hierarchy paths that `tackle_scene_hierarchy` returns — which *looks* like a completions candidate.
  - But completions do not apply to tool arguments — only to prompt arguments and resource-template variables.
  - If tackle ever grows resource templates (e.g. `tackle://editor/gameobject/{path}`), that variable becomes the first real candidate, completing from the live hierarchy.
  - Until then: nothing to build.
- **Cite:** [MCP — Completion](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/completion)
- **What you enter** (the exchange shape, for when a surface exists — tackle serves none today):

```json
→ { "method": "completion/complete",
    "params": {
      "ref": { "type": "ref/resource", "name": "tackle://editor/gameobject/{path}" },
      "argument": { "name": "path", "value": "Seraphine" } } }

← { "result": { "completion": {
      "values": ["Seraphine (factory)", "Seraphine (factory)/Hips"],
      "total": 2, "hasMore": false } } }
```

## 5. Structured-output candidates

- **The finding:** **no tool returns `structuredContent`, and none declares `outputSchema`.**
  - In source, every result — read proxy replies and write outcomes alike — is funnelled through `text_result` (`src/server.rs:137`), which wraps a single text content block; the editor's replies are JSON payloads serialized into that text.
  - Verified live in the empty state: the `no editor connected` failure arrives as an `isError` text result with no structured content.
  - With an editor connected the success payloads are the same JSON the five `tackle://editor/*` resources serve as `application/json` — the shape discipline exists at the bridge; only the MCP-level declaration and emission are missing.
- **Recommendation:** declare `outputSchema` and emit `structuredContent` alongside the text, reads first — their shapes are the editor's own reply shapes, already stable enough to serve as resources.
- **Cite:** [MCP — Tools (`outputSchema` / `structuredContent`)](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

- **Candidate 1 — tackle_editor_state** (the first call every session makes; field set from the tool definition, to be pinned from the bridge reply at implementation time)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "unityVersion": { "type": "string" }, "projectName": { "type": "string" }, "projectPath": { "type": "string" }, "sceneName": { "type": "string" }, "scenePath": { "type": "string" }, "isPlaying": { "type": "boolean" }, "isCompiling": { "type": "boolean" }, "queueDepth": { "type": "integer" } }, "required": ["isPlaying", "isCompiling"] }
```

- **Candidate 2 — tackle_scene_hierarchy** (the pagination envelope is already contractual: offset/limit in, totalCount and truncation out)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "nodes": { "type": "array", "items": { "type": "object", "properties": { "name": { "type": "string" }, "path": { "type": "string" }, "active": { "type": "boolean" }, "childCount": { "type": "integer" }, "depth": { "type": "integer" } } } }, "totalCount": { "type": "integer" }, "truncated": { "type": "boolean" } }, "required": ["nodes", "totalCount", "truncated"] }
```

- **Candidate 3 — tackle_gameobject_properties** (and the identical properties payload returned by `tackle_gameobject_create`, `tackle_gameobject_modify` and `tackle_prefab_instantiate` — one schema serves four tools)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "path": { "type": "string" }, "name": { "type": "string" }, "activeSelf": { "type": "boolean" }, "activeInHierarchy": { "type": "boolean" }, "tag": { "type": "string" }, "layer": { "type": "string" }, "childCount": { "type": "integer" }, "components": { "type": "array", "items": { "type": "string" } } }, "required": ["path", "name", "components"] }
```

- **Candidate 4 — tackle_console** (entries are already fielded: message, file, line, mode, identifier)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "entries": { "type": "array", "items": { "type": "object", "properties": { "message": { "type": "string" }, "file": { "type": "string" }, "line": { "type": "integer" }, "mode": { "type": "integer" }, "identifier": { "type": "string" } } } } }, "required": ["entries"] }
```

- **Candidate 5 — tackle_script_create / tackle_script_patch** (the compile read-back is the receipt callers actually branch on: compiled + error CS diagnostics)
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "compiled": { "type": "boolean" }, "diagnostics": { "type": "array", "items": { "type": "object", "properties": { "code": { "type": "string" }, "message": { "type": "string" }, "file": { "type": "string" }, "line": { "type": "integer" } } } } }, "required": ["compiled", "diagnostics"] }
```

- **The remaining tools** (tackle_project_info, tackle_selection, and the write receipts — batch, undo/redo's "whether one was undone/redone", scene_save):
  - Follow the same pattern at lower urgency — declare once each shape is pinned from the bridge reply.
- **What stays text: error results, deliberately.**
  - The dominant failure is one sentence — `no editor connected` — and the `isError` flag already carries the machine-readable part.
  - Editor-side errors (a bad path, a refused save) are likewise sentences the caller must read, not shapes a client validates.

## 6. Gaps summary — the backlog this doc creates, ordered by value

- **1. `instructions` is one 685-char line, and its most important rule sits past the truncation window.**
  - The string exists and its content is good — but a client showing only the first 250 chars of the first line never sees the idempotency-key contract, the one rule a write caller must not miss; and the string carries no skip rule and no `no editor connected` failure behaviour.
  - Fix: replace the string in `get_info` (`src/server.rs:349`) with the §1 draft (1,389 chars, first line 172). One string, no surface change.
- **2. No tool declares all four annotation hints; nine of twelve writes take `destructiveHint` from the spec default.**
  - The default is **true**, so the four additive-only writes — `tackle_component_add`, `tackle_gameobject_create`, `tackle_prefab_instantiate`, `tackle_script_create` — are presented to clients as destructive, indistinguishable from `tackle_gameobject_delete`.
  - Five more writes (modify, script_patch, scene_save, undo, redo) are destructive in truth but only by default, not by declaration; the reads likewise leave two hints unset.
  - Fix: complete the annotation objects in `src/tools.json` per §3 — declaration-only, no behaviour change. The one annotation that matters most, `idempotentHint: true` on the writes, is already correct and mechanism-backed.
- **3. `outputSchema` declared on 0 of 18 tools; `structuredContent` never returned.**
  - Every payload is editor JSON flattened into a text block by `text_result`; clients must re-parse text to consume data the bridge already holds as JSON (and already serves as `application/json` resources).
  - Fix: emit `structuredContent` beside the text and declare `outputSchema`, reads first (§5).
- **4. `prompts/list` and `resources/templates/list` answer `-32601` instead of empty lists.**
  - The capabilities are honestly undeclared, but a probing client gets a method error where the fleet's shape is an empty list.
  - Fix: answer both with empty lists.
- **5. The no-editor failure has two different shapes by surface.**
  - `tools/call` returns an `isError` text result (`no editor connected`); `resources/read` returns a `-32603` protocol error with the same message.
  - Same condition, two contracts for a client to handle. Fix: pick one shape (the `isError` result is the more informative) and use it on both surfaces.
- **Everything else probed needs no work:**
  - The capability declarations, including the genuinely-backed proxied-resources declaration
  - The extensions declaration and the scene-view Apps surface
  - `idempotentHint` on all twelve writes, and `openWorldHint: false` on all 18 tools
  - The absence of completions and prompts
