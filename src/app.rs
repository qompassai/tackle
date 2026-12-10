//! The MCP Apps surface (SEP-1865, `io.modelcontextprotocol/ui`).
//!
//! One read-only App: the Unity scene view. The server advertises
//! the Apps extension in its capabilities, declares the view as an
//! ordinary `ui://` resource carrying the Apps MIME type, and links
//! it from `tackle_scene_hierarchy` via the tool's
//! `_meta.ui.resourceUri`. The HTML is a single self-contained file
//! (no external origins — the resource's `_meta.ui.csp` allows
//! none) rendered from a live editor snapshot taken at read time
//! (scene hierarchy + editor state + project info + console, one
//! bounded pass over the bridge: four commands, each under the
//! bridge's own call deadline); when a host's bridge answers, the
//! page can refresh its hierarchy by calling
//! `tackle_scene_hierarchy` through the host.
//!
//! Graceful degradation is structural, not a fallback path:
//! `tackle_scene_hierarchy` (and the other backing tools) keep
//! returning their complete results as ordinary text whether or
//! not the client declared the extension. The App is an
//! enhancement for hosts that render it, never the only path to
//! the data. Built from the gunsmith pilot pattern of record
//! (gunsmith 0.4.0, `pax/gunsmith-apps-pilot-20261209` @ `250f4a0`)
//! and the `local-mcp-apps` skill; the wannier Apps template had
//! not landed when this lane was dispatched.

use rmcp::model::{MetaObject, Resource};
use serde_json::{Map, Value, json};

/// The Apps extension identifier (SEP-1865).
pub const UI_EXTENSION_ID: &str = "io.modelcontextprotocol/ui";

/// The one Apps resource this server serves.
pub const VIEW_URI: &str = "ui://tackle/scene-view";

/// The Apps profile MIME type the view is served as.
pub const APP_MIME_TYPE: &str = "text/html;profile=mcp-app";

/// The settings object advertised for the extension: the MIME
/// types this server can serve as Apps.
pub fn extension_settings() -> Map<String, Value> {
    let mut settings = Map::new();
    settings.insert(
        "mimeTypes".to_string(),
        json!(["text/html;profile=mcp-app"]),
    );
    settings
}

/// The resource-level `_meta` for the view: the Apps `ui` object.
/// The page is fully self-contained, so the CSP allows no
/// external origins of any kind and no host permissions are
/// requested.
pub fn resource_ui_meta() -> MetaObject {
    let mut meta = MetaObject::new();
    meta.insert(
        "ui".to_string(),
        json!({
            "csp": {
                "connectDomains": [],
                "resourceDomains": [],
                "frameDomains": [],
                "baseUriDomains": [],
            },
            "permissions": {},
        }),
    );
    meta
}

/// The tool-level `_meta` linking a tool to its App resource.
pub fn tool_ui_meta() -> MetaObject {
    let mut meta = MetaObject::new();
    meta.insert("ui".to_string(), json!({"resourceUri": VIEW_URI}));
    meta
}

/// The scene view as a listable resource.
pub fn view_resource() -> Resource {
    let mut resource = Resource::new(VIEW_URI, "scene-view");
    resource.title = Some("Unity scene view".to_string());
    resource.description = Some(
        "The connected Unity Editor's active scene hierarchy, editor state, project \
         info and console, rendered as an MCP App from a live snapshot taken at read \
         time. The same data is available as ordinary text from the \
         tackle_scene_hierarchy, tackle_editor_state, tackle_project_info and \
         tackle_console tools."
            .to_string(),
    );
    resource.mime_type = Some(APP_MIME_TYPE.to_string());
    resource.meta = Some(resource_ui_meta());
    resource
}

/// Render the scene view HTML from a live snapshot (the four
/// backing reads, taken at read time by the server handler).
pub fn render_view(snapshot: &Value) -> String {
    embed_payload(snapshot)
}

/// Embed a JSON payload in the page. The payload rides in an
/// `application/json` script block; `<` is escaped so an editor
/// payload string (a console message, an object name) can never
/// close the block early.
fn embed_payload(payload: &Value) -> String {
    let raw = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    let safe = raw.replace('<', "\\u003c");
    PAGE.replace("__VIEW_PAYLOAD__", &safe)
}

const PAGE: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Tackle — Unity scene view</title>
<style>
  body { font-family: system-ui, sans-serif; margin: 1rem; color: #1a1a1a; }
  h1 { font-size: 1.15rem; margin: 0 0 .25rem; }
  h2 { font-size: 1rem; margin: 1.1rem 0 .4rem; }
  .sub { color: #555; font-size: .85rem; margin-bottom: .75rem; }
  .warn { color: #b3261e; font-size: .85rem; }
  ul.tree { list-style: none; padding-left: 1.1rem; font-size: .85rem; }
  ul.tree > li { margin: .12rem 0; }
  .inactive { color: #888; }
  pre { background: #f5f5f5; padding: .5rem; overflow-x: auto; font-size: .78rem; }
  table { border-collapse: collapse; font-size: .85rem; }
  td { border-bottom: 1px solid #ddd; padding: .25rem .45rem; vertical-align: top; }
</style>
</head>
<body>
<h1>Unity scene view</h1>
<div class="sub" id="sub">Loading scene…</div>
<h2>Scene hierarchy</h2>
<div id="hierarchy"></div>
<h2>Editor state</h2>
<pre id="editor-state"></pre>
<h2>Project</h2>
<pre id="project"></pre>
<h2>Console</h2>
<div id="console"></div>
<script type="application/json" id="view-data">__VIEW_PAYLOAD__</script>
<script>
"use strict";
function esc(s) {
  return String(s == null ? "" : s).replace(/[&<>"']/g, function (c) {
    return {"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"}[c];
  });
}
function pretty(v) { return JSON.stringify(v, null, 2); }
function nodeItems(payload) {
  if (!payload) return [];
  if (Array.isArray(payload)) return payload;
  var keys = ["nodes", "items", "entries", "roots", "hierarchy", "objects"];
  for (var i = 0; i < keys.length; i++) {
    if (Array.isArray(payload[keys[i]])) return payload[keys[i]];
  }
  return [];
}
function renderHierarchy(payload) {
  var box = document.getElementById("hierarchy");
  box.innerHTML = "";
  var items = nodeItems(payload);
  if (!items.length) {
    var pre = document.createElement("pre");
    pre.textContent = pretty(payload);
    box.appendChild(pre);
    return;
  }
  var ul = document.createElement("ul");
  ul.className = "tree";
  items.forEach(function (n) {
    var li = document.createElement("li");
    var depth = typeof n.depth === "number" ? n.depth : 0;
    li.style.marginLeft = (depth * 1.1) + "rem";
    if (n.active === false) li.className = "inactive";
    li.textContent =
      (n.name == null ? "(unnamed)" : String(n.name)) +
      (n.childCount != null ? " · " + n.childCount + " children" : "") +
      (n.path != null ? " · " + n.path : "");
    ul.appendChild(li);
  });
  box.appendChild(ul);
}
function renderConsole(payload) {
  var box = document.getElementById("console");
  box.innerHTML = "";
  var items = nodeItems(payload);
  if (!items.length) {
    var pre = document.createElement("pre");
    pre.textContent = pretty(payload);
    box.appendChild(pre);
    return;
  }
  var table = document.createElement("table");
  items.forEach(function (e) {
    var tr = document.createElement("tr");
    var kind = document.createElement("td");
    kind.textContent = e.type != null ? String(e.type) : (e.kind != null ? String(e.kind) : "");
    var msg = document.createElement("td");
    msg.textContent = e.message != null ? String(e.message) : pretty(e);
    tr.appendChild(kind);
    tr.appendChild(msg);
    table.appendChild(tr);
  });
  box.appendChild(table);
}
function render(snap) {
  var sub = document.getElementById("sub");
  if (snap.editorConnected) {
    sub.textContent = "Live snapshot from the connected Unity Editor.";
    sub.className = "sub";
  } else {
    sub.textContent = "No editor connected — the view renders the live (empty) state.";
    sub.className = "warn";
  }
  renderHierarchy(snap.hierarchy);
  document.getElementById("editor-state").textContent = pretty(snap.editorState);
  document.getElementById("project").textContent = pretty(snap.projectInfo);
  renderConsole(snap.console);
}
var initial = JSON.parse(document.getElementById("view-data").textContent);
render(initial);
// MCP Apps bridge (SEP-1865): when a host renders this page, it
// answers ui/initialize over postMessage; the app may then ask
// the host to call tackle_scene_hierarchy and push the fresh
// result back as ui/notifications/tool-result. If no host
// answers, the embedded snapshot above stands — degradation is
// the default.
(function () {
  if (window.parent === window) return;
  var nextId = 1;
  var pending = {};
  window.addEventListener("message", function (ev) {
    var msg = ev.data;
    if (!msg || msg.jsonrpc !== "2.0") return;
    if (msg.id != null && pending[msg.id]) {
      var done = pending[msg.id];
      delete pending[msg.id];
      done(msg.result);
    } else if (msg.method === "ui/notifications/tool-result") {
      var content = (msg.params && msg.params.content) || [];
      for (var i = 0; i < content.length; i++) {
        if (content[i].type === "text") {
          try {
            var snap = JSON.parse(JSON.stringify(initial));
            snap.hierarchy = JSON.parse(content[i].text);
            render(snap);
          } catch (e) { /* keep the embedded snapshot */ }
        }
      }
    }
  });
  function send(method, params) {
    return new Promise(function (resolve) {
      var id = nextId++;
      pending[id] = resolve;
      window.parent.postMessage({jsonrpc: "2.0", id: id, method: method, params: params}, "*");
    });
  }
  send("ui/initialize", {
    protocolVersion: "2026-01-26",
    appInfo: {name: "tackle-scene-view", version: "1"},
    appCapabilities: {}
  }).then(function () {
    return send("tools/call", {name: "tackle_scene_hierarchy", arguments: {}});
  }).then(function (result) {
    var content = (result && result.content) || [];
    for (var i = 0; i < content.length; i++) {
      if (content[i].type === "text") {
        try {
          var snap = JSON.parse(JSON.stringify(initial));
          snap.hierarchy = JSON.parse(content[i].text);
          render(snap);
        } catch (e) { /* keep the embedded snapshot */ }
      }
    }
  }).catch(function () { /* embedded snapshot stands */ });
})();
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_cannot_close_the_script_block() {
        let payload = json!({"x": "</script><script>alert(1)</script>"});
        let page = embed_payload(&payload);
        // The only literal closing script tags are the template's own two.
        assert_eq!(page.matches("</script>").count(), 2);
        assert!(page.contains("\\u003c/script>"));
    }

    #[test]
    fn view_resource_carries_the_apps_shape() {
        let resource = view_resource();
        assert_eq!(resource.uri, VIEW_URI);
        assert_eq!(resource.mime_type.as_deref(), Some(APP_MIME_TYPE));
        let meta = resource.meta.expect("resource _meta");
        let ui = meta.get("ui").expect("ui object");
        assert_eq!(ui["csp"]["connectDomains"], json!([]));
        assert_eq!(ui["csp"]["resourceDomains"], json!([]));
        assert_eq!(ui["csp"]["frameDomains"], json!([]));
        assert_eq!(ui["csp"]["baseUriDomains"], json!([]));
        assert_eq!(ui["permissions"], json!({}));
    }

    #[test]
    fn extension_settings_name_the_apps_mime_type() {
        let settings = extension_settings();
        assert_eq!(settings["mimeTypes"], json!([APP_MIME_TYPE]));
    }

    #[test]
    fn render_view_embeds_the_snapshot() {
        let snapshot = json!({
            "editorConnected": true,
            "hierarchy": {"nodes": [{"name": "FixtureRoot", "depth": 0}]},
            "editorState": {"isPlaying": false},
            "projectInfo": {"projectName": "FixtureProject"},
            "console": {"entries": []},
        });
        let page = render_view(&snapshot);
        assert!(
            page.contains("\"name\":\"FixtureRoot\""),
            "live data embedded"
        );
        assert!(page.contains("id=\"view-data\""), "payload block present");
        assert!(!page.contains("src=\"http"), "no external resources");
    }
}
