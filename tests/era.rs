//! Era gates (fleet D-113 standardization, Brief B stage B1): the
//! migrated server speaks the modern MCP era only (2026-07-28).
//! Legacy contact is refused with the designed typed errors and the
//! server survives every refusal; the served tool and resource
//! definitions are byte-identical to the U1 (rmcp 3.3) baseline
//! captured in tests/fixtures/. Frames are raw strings and
//! responses are correlated by JSON-RPC id.

use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

const DEADLINE: Duration = Duration::from_secs(20);

const META: &str = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientInfo":{"name":"era-test","version":"0"},"io.modelcontextprotocol/clientCapabilities":{}}"#;
const LEGACY_META: &str = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2025-06-18","io.modelcontextprotocol/clientInfo":{"name":"era-test","version":"0"},"io.modelcontextprotocol/clientCapabilities":{}}"#;

fn discover(id: u64) -> String {
    format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"server/discover","params":{{{META}}}}}"#)
}

fn frame(id: u64, method: &str, params: &str) -> String {
    let params = if params.is_empty() {
        META.to_string()
    } else {
        format!("{params},{META}")
    };
    format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{{{params}}}}}"#)
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    listener.local_addr().expect("address").port()
}

fn spawn(state_dir: &Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_tackle"))
        .env("TACKLE_STATE_DIR", state_dir)
        .env("TACKLE_PORT", free_port().to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn tackle")
}

fn finish_raw(mut child: Child, requests: &[String]) -> Vec<String> {
    {
        let mut stdin = child.stdin.take().expect("stdin");
        for request in requests {
            if writeln!(stdin, "{request}").is_err() {
                break;
            }
        }
    }
    let started = Instant::now();
    while child.try_wait().expect("poll").is_none() {
        if started.elapsed() > DEADLINE {
            child.kill().expect("kill");
            panic!("tackle did not exit within {DEADLINE:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output: Output = child.wait_with_output().expect("output");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_string)
        .collect()
}

fn finish(child: Child, requests: &[String]) -> Vec<Value> {
    finish_raw(child, requests)
        .iter()
        .map(|line| serde_json::from_str::<Value>(line).expect("stdout is JSON-RPC only"))
        .collect()
}

/// Split a compact JSON array's text into its top-level object
/// spans (brace-depth scan, string- and escape-aware).
fn split_top_level_objects(array: &str) -> Vec<&str> {
    let bytes = array.as_bytes();
    let mut spans = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (index, &byte) in bytes.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' => {
                if depth == 1 {
                    start = index;
                }
                depth += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 1 {
                    spans.push(&array[start..=index]);
                }
            }
            _ => {}
        }
    }
    spans
}

fn by_id(frames: &[Value], id: u64) -> &Value {
    frames
        .iter()
        .find(|response| response["id"] == id)
        .unwrap_or_else(|| panic!("no response with id {id}"))
}

#[test]
fn ok_discover_advertises_only_the_modern_era() {
    let state = tempfile::tempdir().expect("temp");
    let frames = finish(spawn(state.path()), &[discover(1)]);
    let result = &by_id(&frames, 1)["result"];
    assert_eq!(
        result["supportedVersions"],
        serde_json::json!(["2026-07-28"])
    );
    let info = &result["_meta"]["io.modelcontextprotocol/serverInfo"];
    assert_eq!(info["name"], "tackle");
    assert_eq!(info["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn ok_tools_list_is_byte_identical_to_the_u1_baseline() {
    // B1 form of this gate: the whole array equalled the U1 fixture.
    // B2 grows the surface to 18 tools, so the gate's durable form
    // is per-entry: every U1 read definition appears verbatim in the
    // served list (checked on the raw wire line, since a parsed
    // Value would reorder object keys), and the full surface is the
    // six reads plus the twelve U2 writes.
    let state = tempfile::tempdir().expect("temp");
    let lines = finish_raw(
        spawn(state.path()),
        &[discover(1), frame(2, "tools/list", "")],
    );
    let line = lines
        .iter()
        .find(|line| line.contains("\"id\":2"))
        .expect("tools/list response line");
    // Apps amendment (SEP-1865): the tackle_scene_hierarchy
    // DEFINITION carries exactly one addition over U1 — the
    // `_meta.ui.resourceUri` link to the scene view. Pin that
    // fragment verbatim, remove it, and the U1 byte-pin below
    // then runs on the line exactly as before.
    let apps_link = r#","_meta":{"ui":{"resourceUri":"ui://tackle/scene-view"}}"#;
    assert!(
        line.contains(apps_link),
        "scene_hierarchy must carry the Apps link: {line}"
    );
    let line = &line.replace(apps_link, "");
    // The fixture's per-entry byte spans, cut from the fixture text
    // itself (re-serializing a parsed Value would reorder keys).
    let fixture = include_str!("fixtures/tools-list-u1.json").trim();
    for entry_bytes in split_top_level_objects(fixture) {
        assert!(
            line.contains(entry_bytes),
            "U1 tool definition drifted: {entry_bytes}"
        );
    }
    let frames: Vec<Value> = lines
        .iter()
        .map(|line| serde_json::from_str(line).expect("json"))
        .collect();
    let tools = by_id(&frames, 2)["result"]["tools"]
        .as_array()
        .expect("tools")
        .clone();
    let mut names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().expect("name"))
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "tackle_batch_execute",
            "tackle_component_add",
            "tackle_component_remove",
            "tackle_console",
            "tackle_editor_state",
            "tackle_gameobject_create",
            "tackle_gameobject_delete",
            "tackle_gameobject_modify",
            "tackle_gameobject_properties",
            "tackle_prefab_instantiate",
            "tackle_project_info",
            "tackle_redo",
            "tackle_scene_hierarchy",
            "tackle_scene_save",
            "tackle_script_create",
            "tackle_script_patch",
            "tackle_selection",
            "tackle_undo",
        ]
    );
    // Write tools are annotated as idempotent (the key is part of
    // the call) and closed-world; readOnlyHint is the spec default
    // (false) and is omitted rather than restated.
    for write in [
        "tackle_batch_execute",
        "tackle_component_add",
        "tackle_component_remove",
        "tackle_gameobject_create",
        "tackle_gameobject_delete",
        "tackle_gameobject_modify",
        "tackle_prefab_instantiate",
        "tackle_redo",
        "tackle_scene_save",
        "tackle_script_create",
        "tackle_script_patch",
        "tackle_undo",
    ] {
        let tool = tools
            .iter()
            .find(|tool| tool["name"] == write)
            .expect("write tool present");
        assert_eq!(
            tool["annotations"]["idempotentHint"], true,
            "{write} must carry idempotentHint"
        );
        assert_eq!(tool["annotations"]["openWorldHint"], false);
    }
}

#[test]
fn ok_resources_list_is_byte_identical_to_the_u1_baseline() {
    let state = tempfile::tempdir().expect("temp");
    let lines = finish_raw(
        spawn(state.path()),
        &[discover(1), frame(2, "resources/list", "")],
    );
    let line = lines
        .iter()
        .find(|line| line.contains("\"id\":2"))
        .expect("resources/list response line");
    let baseline = include_str!("fixtures/resources-list-u1.json").trim();
    // Apps amendment (SEP-1865): the served list is the U1 five
    // plus the one ui:// scene view, appended last. Every U1
    // entry span must still appear byte-identically (spans cut
    // from the fixture text, as in the tools/list gate above).
    for entry_bytes in split_top_level_objects(baseline) {
        assert!(
            line.contains(entry_bytes),
            "resources/list drifted from U1: {entry_bytes}\n{line}"
        );
    }
    let frames: Vec<Value> = lines
        .iter()
        .map(|line| serde_json::from_str(line).expect("json"))
        .collect();
    let expected: Value = serde_json::from_str(baseline).expect("fixture parses");
    let served = by_id(&frames, 2)["result"]["resources"]
        .as_array()
        .expect("resources")
        .clone();
    assert_eq!(served.len(), expected.as_array().expect("array").len() + 1);
    assert_eq!(
        Value::Array(served[..served.len() - 1].to_vec()),
        expected,
        "the U1 five lead the list, unchanged and in order"
    );
    let view = &served[served.len() - 1];
    assert_eq!(view["uri"], "ui://tackle/scene-view");
    assert_eq!(view["mimeType"], "text/html;profile=mcp-app");
}

#[test]
fn adv_legacy_initialize_is_refused_and_the_server_survives() {
    let state = tempfile::tempdir().expect("temp");
    let initialize = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"era-test","version":"0"}}}"#.to_string();
    let frames = finish(spawn(state.path()), &[initialize, discover(2)]);
    let refusal = &by_id(&frames, 1)["error"];
    assert_eq!(refusal["code"], -32022);
    assert_eq!(refusal["data"]["requested"], "2025-06-18");
    assert_eq!(
        refusal["data"]["supported"],
        serde_json::json!(["2026-07-28"])
    );
    // The refusal is not a crash: discovery still answers.
    assert_eq!(
        by_id(&frames, 2)["result"]["supportedVersions"],
        serde_json::json!(["2026-07-28"])
    );
}

#[test]
fn adv_legacy_meta_version_is_refused_by_the_sdk_gate() {
    let state = tempfile::tempdir().expect("temp");
    let legacy_call =
        format!(r#"{{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{{{LEGACY_META}}}}}"#);
    let frames = finish(spawn(state.path()), &[legacy_call]);
    assert_eq!(by_id(&frames, 1)["error"]["code"], -32022);
}

#[test]
fn adv_missing_meta_is_refused_by_the_sdk_gate() {
    let state = tempfile::tempdir().expect("temp");
    let bare = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#.to_string();
    let frames = finish(spawn(state.path()), &[bare]);
    assert_eq!(by_id(&frames, 1)["error"]["code"], -32602);
}

#[test]
fn adv_unknown_method_is_refused_by_the_guard() {
    let state = tempfile::tempdir().expect("temp");
    let frames = finish(
        spawn(state.path()),
        &[frame(1, "prompts/list", ""), discover(2)],
    );
    let refusal = &by_id(&frames, 1)["error"];
    assert_eq!(refusal["code"], -32601);
    assert_eq!(
        refusal["message"],
        "method not supported by tackle: prompts/list"
    );
    assert!(by_id(&frames, 2)["result"].is_object());
}

#[test]
fn adv_malformed_frames_are_answered_at_the_byte_level() {
    let state = tempfile::tempdir().expect("temp");
    let frames = finish(
        spawn(state.path()),
        &[
            "this is not json".to_string(),
            "[1,2,3]".to_string(),
            discover(1),
        ],
    );
    let parse = frames
        .iter()
        .find(|f| f["error"]["code"] == -32700)
        .expect("parse error frame");
    assert_eq!(parse["id"], Value::Null);
    let invalid = frames
        .iter()
        .find(|f| f["error"]["code"] == -32600)
        .expect("invalid request frame");
    assert_eq!(invalid["id"], Value::Null);
    assert!(by_id(&frames, 1)["result"].is_object());
}

#[test]
fn adv_notifications_are_dropped_unexecuted() {
    let state = tempfile::tempdir().expect("temp");
    let notification =
        r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"tackle_editor_state","arguments":{}}}"#
            .to_string();
    let frames = finish(spawn(state.path()), &[notification, discover(1)]);
    // Exactly one frame comes back: the discover response. The
    // notification produced none.
    assert_eq!(frames.len(), 1, "{frames:?}");
    assert!(frames[0]["result"].is_object());
}

#[test]
fn adv_oversized_frame_is_refused_and_the_server_survives() {
    let state = tempfile::tempdir().expect("temp");
    let oversized = format!(
        r#"{{"jsonrpc":"2.0","id":9,"method":"tools/list","params":{{"pad":"{}"}}}}"#,
        "x".repeat(4 * 1024 * 1024)
    );
    let frames = finish(spawn(state.path()), &[oversized, discover(1)]);
    let refusal = frames
        .iter()
        .find(|f| f["error"]["code"] == -32700)
        .expect("oversize refusal");
    assert!(
        refusal["error"]["message"]
            .as_str()
            .expect("message")
            .contains("MCP cap"),
        "{refusal}"
    );
    assert!(by_id(&frames, 1)["result"].is_object());
}
