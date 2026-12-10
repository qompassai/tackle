//! The MCP Apps protocol proof (SEP-1865) for the scene view.
//!
//! A scripted client drives the real binary over stdio through
//! two sessions against a fixture Unity Editor (a real WebSocket
//! client against the server's real bridge listener, answering
//! with canned payloads — one console entry carries markup):
//! - Session A declares `io.modelcontextprotocol/ui` in its
//!   client capabilities: discover must advertise the extension
//!   back, the view must be listable and readable as the one
//!   `ui://` resource with the Apps MIME type and the
//!   no-external-origins CSP, and `tackle_scene_hierarchy` must
//!   carry the `_meta.ui.resourceUri` link on its definition.
//! - Session B withholds the extension: `tackle_scene_hierarchy`
//!   must return a byte-identical text result — the App is an
//!   enhancement, never the only path.
//!
//! Plus adversarial reads: an unknown `ui://` URI is a typed
//! refusal, a URI-less read is refused at the era guard, and the
//! markup-carrying console payload cannot break out of the
//! view's embedded JSON block.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use rmcp::ServerHandler;
use serde_json::{Value, json};

use tackle::app;
use tackle::bridge::Bridge;
use tackle::capability::Token;
use tackle::server::TackleServer;

const TIMEOUT: Duration = Duration::from_secs(60);

/// The markup payload the fixture editor's console carries.
const MARKUP: &str = "</script><script>alert(1)</script>";

fn fixture_result(command: &str) -> Value {
    match command {
        "scene_hierarchy" => json!({
            "scene": "FixtureScene",
            "totalCount": 2,
            "truncated": false,
            "nodes": [
                {"name": "FixtureRoot", "active": true, "childCount": 1, "depth": 0, "path": "FixtureRoot"},
                {"name": "FixtureChild", "active": true, "childCount": 0, "depth": 1, "path": "FixtureRoot/FixtureChild"},
            ],
        }),
        "editor_state" => {
            json!({"isPlaying": false, "isPaused": false, "activeScene": "FixtureScene"})
        }
        "project_info" => json!({"projectName": "FixtureProject", "unityVersion": "6000.0.0f1"}),
        "console" => json!({
            "entries": [
                {"type": "Log", "message": "fixture boot ok"},
                {"type": "Warning", "message": format!("markup probe: {MARKUP}")},
            ],
        }),
        _ => json!({}),
    }
}

/// Spawn the fixture editor on its own thread: wait for the
/// server's capability file, connect with its token, then answer
/// every bridge command with the fixture payloads until the
/// socket closes. Signals once connected.
fn spawn_editor(state_dir: &Path, port: u16, ready: mpsc::Sender<()>) {
    let state_dir = state_dir.to_path_buf();
    std::thread::spawn(move || {
        let file = state_dir.join("capability/editor.json");
        for _ in 0..500 {
            if file.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let body: Value =
            serde_json::from_str(&std::fs::read_to_string(&file).expect("capability file"))
                .expect("capability json");
        let token = body["token"].as_str().expect("token").to_string();
        let runtime = tokio::runtime::Runtime::new().expect("runtime");
        runtime.block_on(async move {
            let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            let bearer: &'static str = Box::leak(format!("Bearer {token}").into_boxed_str());
            let mut editor = common::connect(address, "/editor", &[("authorization", bearer)])
                .await
                .expect("fixture editor connects");
            let _ = ready.send(());
            // Answer until the socket closes; a closed socket
            // panics out of next_command and ends this thread,
            // which is the fixture's whole lifecycle.
            loop {
                let frame = common::next_command(&mut editor).await;
                let id = frame["id"].clone();
                let command = frame["command"].as_str().unwrap_or_default().to_string();
                let reply = json!({"id": id, "ok": true, "result": fixture_result(&command)});
                common::send_text(&mut editor, reply.to_string()).await;
            }
        });
    });
}

// ---------- scripted client ----------

struct Session {
    stdin: std::process::ChildStdin,
    lines: mpsc::Receiver<String>,
    next_id: i64,
    _child: Child,
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    listener.local_addr().expect("address").port()
}

fn spawn_server(state_dir: &Path, port: u16) -> Session {
    let mut child = Command::new(env!("CARGO_BIN_EXE_tackle"))
        .env("TACKLE_STATE_DIR", state_dir)
        .env("TACKLE_PORT", port.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn tackle");
    let stdin = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take().expect("stdout");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if tx.send(line.clone()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    Session {
        stdin,
        lines: rx,
        next_id: 0,
        _child: child,
    }
}

/// A server session with the fixture editor attached.
fn spawn_fixture() -> (Session, tempfile::TempDir) {
    let state = tempfile::tempdir().expect("temp state dir");
    let port = free_port();
    let (ready_tx, ready_rx) = mpsc::channel();
    spawn_editor(state.path(), port, ready_tx);
    let mut session = spawn_server(state.path(), port);
    ready_rx
        .recv_timeout(TIMEOUT)
        .expect("fixture editor connected");
    // The bridge slot is set just after the upgrade; poll a cheap
    // read until the session is live.
    for _ in 0..100 {
        let text = session.call_tool_text("tackle_editor_state", json!({}), &json!({}));
        if text != "no editor connected" {
            return (session, state);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("fixture editor session never became live");
}

fn meta(client_capabilities: Value) -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "apps-test", "version": "0"},
        "io.modelcontextprotocol/clientCapabilities": client_capabilities,
    })
}

impl Session {
    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let frame = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let mut line = serde_json::to_string(&frame).unwrap();
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).unwrap();
        self.stdin.flush().unwrap();
        loop {
            let line = self
                .lines
                .recv_timeout(TIMEOUT)
                .unwrap_or_else(|_| panic!("no response to {method} within {TIMEOUT:?}"));
            let frame: Value = serde_json::from_str(&line).expect("response is JSON");
            if frame.get("id").and_then(Value::as_i64) == Some(id) {
                return frame;
            }
        }
    }

    fn discover(&mut self, client_capabilities: Value) -> Value {
        let frame = self.rpc(
            "server/discover",
            json!({"_meta": meta(client_capabilities)}),
        );
        assert!(frame.get("result").is_some(), "discover failed: {frame}");
        frame["result"].clone()
    }

    /// The RAW text of a `tackle_scene_hierarchy` result — the
    /// degradation comparison is on bytes, not parsed values.
    fn call_hierarchy_text(&mut self, client_capabilities: &Value) -> String {
        let frame = self.rpc(
            "tools/call",
            json!({
                "name": "tackle_scene_hierarchy",
                "arguments": {},
                "_meta": meta(client_capabilities.clone()),
            }),
        );
        let result = frame
            .get("result")
            .unwrap_or_else(|| panic!("no result: {frame}"));
        assert_ne!(
            result.get("isError").and_then(Value::as_bool),
            Some(true),
            "tackle_scene_hierarchy errored: {frame}"
        );
        result["content"][0]["text"]
            .as_str()
            .expect("text content")
            .to_string()
    }

    fn call_tool_text(
        &mut self,
        name: &str,
        arguments: Value,
        client_capabilities: &Value,
    ) -> String {
        let frame = self.rpc(
            "tools/call",
            json!({
                "name": name,
                "arguments": arguments,
                "_meta": meta(client_capabilities.clone()),
            }),
        );
        let result = frame
            .get("result")
            .unwrap_or_else(|| panic!("no result: {frame}"));
        result["content"][0]["text"]
            .as_str()
            .expect("text content")
            .to_string()
    }
}

// ---------- validation half ----------

#[test]
fn capabilities_advertise_the_apps_extension() {
    let server = TackleServer::new(Bridge::new(Token::from_string("ab".repeat(32))));
    let info = server.get_info();
    let caps = &info.capabilities;
    assert!(caps.tools.is_some(), "tools capability kept");
    assert!(caps.resources.is_some(), "resources capability kept");
    let extensions = caps.extensions.as_ref().expect("extensions advertised");
    let ui = extensions
        .get(app::UI_EXTENSION_ID)
        .expect("Apps extension advertised");
    assert_eq!(ui["mimeTypes"], json!([app::APP_MIME_TYPE]));
}

#[test]
fn apps_session_negotiates_fetches_and_falls_back() {
    let ui_caps = json!({
        "io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}
    });

    // Session A — the client declares the Apps extension.
    let (mut a, _state_a) = spawn_fixture();
    let discovered = a.discover(ui_caps.clone());
    let extensions = &discovered["capabilities"]["extensions"];
    assert_eq!(
        extensions["io.modelcontextprotocol/ui"]["mimeTypes"],
        json!(["text/html;profile=mcp-app"]),
        "discover advertises the Apps extension: {discovered}"
    );
    assert!(
        discovered["capabilities"]["tools"].is_object(),
        "tools capability advertised"
    );
    assert!(
        discovered["capabilities"]["resources"].is_object(),
        "resources capability advertised"
    );

    let frame = a.rpc("resources/list", json!({"_meta": meta(ui_caps.clone())}));
    let resources = frame["result"]["resources"]
        .as_array()
        .expect("resources array");
    let ui_resources: Vec<&Value> = resources
        .iter()
        .filter(|r| r["uri"].as_str().unwrap_or_default().starts_with("ui://"))
        .collect();
    assert_eq!(
        ui_resources.len(),
        1,
        "exactly one ui:// surface: {resources:?}"
    );
    let resource = ui_resources[0];
    assert_eq!(resource["uri"], app::VIEW_URI);
    assert_eq!(resource["mimeType"], app::APP_MIME_TYPE);
    let csp = &resource["_meta"]["ui"]["csp"];
    for key in [
        "connectDomains",
        "resourceDomains",
        "frameDomains",
        "baseUriDomains",
    ] {
        assert_eq!(csp[key], json!([]), "CSP {key} allows no external origins");
    }
    assert_eq!(resource["_meta"]["ui"]["permissions"], json!({}));

    let frame = a.rpc(
        "resources/read",
        json!({"uri": app::VIEW_URI, "_meta": meta(ui_caps.clone())}),
    );
    let contents = frame["result"]["contents"]
        .as_array()
        .expect("contents array");
    assert_eq!(contents.len(), 1);
    assert_eq!(contents[0]["mimeType"], app::APP_MIME_TYPE);
    assert_eq!(
        contents[0]["_meta"]["ui"]["csp"]["connectDomains"],
        json!([]),
        "read content carries the same CSP _meta"
    );
    let html = contents[0]["text"].as_str().expect("html text");
    assert!(
        html.contains("\"name\":\"FixtureRoot\""),
        "view renders live fixture data"
    );
    assert!(html.contains("id=\"view-data\""), "payload block present");
    // The fixture console's markup payload cannot close the
    // embedded JSON block: the only literal closing script tags
    // in the page are the template's own two.
    assert_eq!(
        html.matches("</script>").count(),
        2,
        "markup escaped: {html}"
    );
    assert!(html.contains("\\u003c/script>"));

    let frame = a.rpc("tools/list", json!({"_meta": meta(ui_caps.clone())}));
    let tools = frame["result"]["tools"].as_array().expect("tools array");
    let hierarchy = tools
        .iter()
        .find(|t| t["name"] == "tackle_scene_hierarchy")
        .expect("tackle_scene_hierarchy served");
    assert_eq!(
        hierarchy["_meta"]["ui"]["resourceUri"],
        app::VIEW_URI,
        "the backing tool's definition links its App resource"
    );

    let text_a = a.call_hierarchy_text(&ui_caps);
    assert!(
        text_a.contains("FixtureRoot"),
        "session A text is the fixture hierarchy: {text_a}"
    );
    drop(a);

    // Session B — the client withholds the extension entirely.
    let (mut b, _state_b) = spawn_fixture();
    b.discover(json!({}));
    let text_b = b.call_hierarchy_text(&json!({}));
    assert_eq!(
        text_a, text_b,
        "the hierarchy text is byte-identical with and without the extension"
    );
    drop(b);
}

// ---------- adversarial half ----------

#[test]
fn unknown_resource_read_is_a_typed_refusal() {
    let state = tempfile::tempdir().expect("temp state dir");
    let mut s = spawn_server(state.path(), free_port());
    s.discover(json!({}));
    let frame = s.rpc(
        "resources/read",
        json!({"uri": "ui://tackle/nope", "_meta": meta(json!({}))}),
    );
    let error = frame.get("error").expect("error frame");
    assert_eq!(error["code"], -32602, "invalid params: {frame}");
    assert!(
        error["message"]
            .as_str()
            .unwrap_or("")
            .contains("unknown resource"),
        "message names the refusal: {frame}"
    );
}

#[test]
fn read_without_uri_is_refused_at_the_guard() {
    let state = tempfile::tempdir().expect("temp state dir");
    let mut s = spawn_server(state.path(), free_port());
    s.discover(json!({}));
    let frame = s.rpc("resources/read", json!({"_meta": meta(json!({}))}));
    let error = frame.get("error").expect("error frame");
    assert_eq!(error["code"], -32602, "guard params error: {frame}");
    assert_eq!(error["message"], "resources/read requires a uri");
}
