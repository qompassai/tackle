//! Byte-level protocol-era guard for tackle's stdio transport.
//!
//! tackle serves exactly one protocol era, 2026-07-28 (the fleet
//! D-113 standardization). The guard owns the real stdin/stdout byte
//! streams and inspects every newline-delimited frame before the
//! rmcp SDK can see it:
//!
//! - `initialize` in any version is refused with the fleet's −32022
//!   era refusal; the modern discovery handshake is
//!   `server/discover`.
//! - Malformed JSON and non-object frames are answered at the byte
//!   level (−32700 / −32600); the SDK never sees them.
//! - Notifications (frames without an `id`) are dropped silently and
//!   never executed.
//! - Requests outside tackle's surface are answered −32601 here.
//! - Supported requests are normalized (missing `params` becomes
//!   `{}`; the tools/call shape is completed) and forwarded to the
//!   SDK over an in-process duplex. `resources/read` is
//!   shape-validated here instead: a missing or non-string `uri`
//!   is refused at the guard with −32602.
//!
//! The shape follows the fleet template proven in theodolite's and
//! ache's guards. tackle's pre-standardization baseline was rmcp
//! 3.3's own framing, so the refusal shapes here are the fleet's
//! designed shapes, not reproductions of a hand-rolled baseline.

use std::sync::Arc;

use serde_json::{Value, json};
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, Stdin, Stdout,
    WriteHalf,
};
use tokio::sync::Mutex;

/// Longest accepted client frame, in bytes (the fleet's 4 MiB
/// default; tackle's pre-standardization transport had no documented
/// cap of its own).
pub const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;

/// The one protocol era tackle serves.
pub const MODERN_VERSION: &str = "2026-07-28";

const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;
const UNSUPPORTED_PROTOCOL_VERSION: i32 = -32022;

/// Stdout shared by the guard (its own error frames) and the pump
/// (SDK responses); one line is written per lock, never interleaved.
pub type SharedStdout = Arc<Mutex<Stdout>>;

/// Response-ordering state shared by the guard and the pump: the
/// ids of forwarded requests whose SDK response has not yet been
/// written to stdout. The SDK answers strictly in request order;
/// the guard therefore never writes one of its own frames while an
/// earlier forwarded request is unanswered (without this, a guard
/// frame — answered instantly — overtakes the SDK's first response,
/// which pays the service bootstrap latency).
pub struct Ordering {
    outstanding: Mutex<Vec<Value>>,
    drained: tokio::sync::Notify,
}

impl Ordering {
    pub fn new() -> Arc<Self> {
        Arc::new(Ordering {
            outstanding: Mutex::new(Vec::new()),
            drained: tokio::sync::Notify::new(),
        })
    }

    async fn track(&self, id: Value) {
        self.outstanding.lock().await.push(id);
    }

    async fn complete(&self, id: &Value) {
        {
            let mut queue = self.outstanding.lock().await;
            if let Some(pos) = queue.iter().position(|q| q == id) {
                queue.remove(pos);
            }
        }
        self.drained.notify_waiters();
    }

    /// Wait until no forwarded request is unanswered. Bounded: if
    /// the SDK died mid-request its response will never come, and
    /// the guard must go on answering framing errors regardless.
    async fn wait_drained(&self) {
        let deadline = std::time::Duration::from_secs(5);
        let _ = tokio::time::timeout(deadline, async {
            loop {
                let notified = self.drained.notified();
                if self.outstanding.lock().await.is_empty() {
                    return;
                }
                notified.await;
            }
        })
        .await;
    }
}

fn error_frame(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The designed refusal of legacy-era contact (the SDK's own
/// `unsupported_protocol_version` payload shape).
fn unsupported_version_frame(id: Value, requested: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": UNSUPPORTED_PROTOCOL_VERSION,
            "message": "Unsupported protocol version",
            "data": {"requested": requested, "supported": [MODERN_VERSION]}
        }
    })
}

/// What the guard does with one inbound line.
#[derive(Debug, PartialEq)]
enum Action {
    /// Forward this (possibly shape-normalized) frame to the SDK.
    Forward(Value),
    /// Answer it here; the SDK never sees it.
    Respond(Value),
    /// Drop silently (blank line, notification).
    Drop,
}

/// Classify one line. Pure: unit-tested without any transport.
fn classify(line: &[u8]) -> Action {
    let text = String::from_utf8_lossy(line);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Action::Drop;
    }
    let value: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(error) => {
            return Action::Respond(error_frame(
                Value::Null,
                PARSE_ERROR,
                &format!("parse error: {error}"),
            ));
        }
    };
    let Some(object) = value.as_object() else {
        return Action::Respond(error_frame(
            Value::Null,
            INVALID_REQUEST,
            "request must be a JSON object",
        ));
    };
    // No `id` key: a notification. Dropped silently — and never
    // executed.
    if !object.contains_key("id") {
        return Action::Drop;
    }
    let id = object.get("id").cloned().unwrap_or(Value::Null);
    let method = object.get("method").and_then(Value::as_str).unwrap_or("");
    match method {
        "initialize" => {
            let requested = object
                .get("params")
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str)
                .map_or(Value::Null, |v| Value::String(v.to_string()));
            Action::Respond(unsupported_version_frame(id, requested))
        }
        "server/discover" | "ping" | "tools/list" | "resources/list" => {
            Action::Forward(normalize_params(value))
        }
        "tools/call" => Action::Forward(normalize_call(value)),
        "resources/read" => match validate_read(&value) {
            // Shape-validated at the guard, the way tools/call's
            // name is: a missing or non-string `uri` is refused
            // here with the baseline -32602; a well-shaped read is
            // forwarded to the handler, which owns the unknown-URI
            // refusal. (The Apps enabling fix, per the gunsmith
            // pilot's guard: resources methods must reach the SDK,
            // and a URI-less read must not.)
            Ok(()) => Action::Forward(normalize_params(value)),
            Err(message) => Action::Respond(error_frame(id, INVALID_PARAMS, message)),
        },
        other => Action::Respond(error_frame(
            id,
            METHOD_NOT_FOUND,
            &format!("method not supported by tackle: {other}"),
        )),
    }
}

/// A missing or non-object `params` is normalized to `{}` so the
/// SDK's typed envelope always parses.
fn normalize_params(mut value: Value) -> Value {
    let object = value.as_object_mut().expect("classified object");
    match object.get("params") {
        Some(p) if p.is_object() => {}
        _ => {
            object.insert("params".to_string(), json!({}));
        }
    }
    value
}

/// Ensure `params` exists as an object and return the frame's
/// params map for further normalization.
fn params_map(value: &mut Value) -> &mut serde_json::Map<String, Value> {
    let object = value.as_object_mut().expect("classified object");
    match object.get("params") {
        Some(p) if p.is_object() => {}
        _ => {
            object.insert("params".to_string(), json!({}));
        }
    }
    object
        .get_mut("params")
        .and_then(Value::as_object_mut)
        .expect("params normalized to an object")
}

/// Complete a `tools/call` frame: a missing or non-string `name`
/// becomes the empty string and non-object `arguments` become `{}`
/// so the SDK's typed request parses and the handler's own
/// validation answers (unknown tool / argument errors).
fn normalize_call(mut value: Value) -> Value {
    let params = params_map(&mut value);
    match params.get("name") {
        Some(n) if n.is_string() => {}
        _ => {
            params.insert("name".to_string(), Value::String(String::new()));
        }
    }
    if let Some(arguments) = params.get("arguments")
        && !arguments.is_object()
    {
        params.insert("arguments".to_string(), json!({}));
    }
    value
}

/// Validate a `resources/read` frame's shape: `params.uri` must
/// be present and a string. Anything else is the guard's own
/// typed refusal, answered before the frame reaches the SDK.
fn validate_read(value: &Value) -> Result<(), &'static str> {
    match value.get("params").and_then(|p| p.get("uri")) {
        Some(Value::String(_)) => Ok(()),
        _ => Err("resources/read requires a uri"),
    }
}

async fn write_frame(stdout: &SharedStdout, frame: &Value) {
    let mut line = serde_json::to_string(frame).unwrap_or_default();
    line.push('\n');
    let mut out = stdout.lock().await;
    let _ = out.write_all(line.as_bytes()).await;
    let _ = out.flush().await;
}

async fn write_bytes(stdout: &SharedStdout, bytes: &[u8]) {
    let mut out = stdout.lock().await;
    let _ = out.write_all(bytes).await;
    let _ = out.flush().await;
}

/// One inbound line, bounded: the error trips when the content
/// (excluding the newline) reaches [`MAX_LINE_BYTES`]; an oversized
/// line's remainder is drained.
enum LineOutcome {
    Line(Vec<u8>),
    Oversized,
    Eof,
}

async fn next_line<R: AsyncBufRead + Unpin>(reader: &mut R) -> std::io::Result<LineOutcome> {
    let mut out: Vec<u8> = Vec::new();
    let mut content_len = 0usize;
    let mut oversized = false;
    loop {
        let chunk = reader.fill_buf().await?;
        if chunk.is_empty() {
            return Ok(if oversized {
                LineOutcome::Oversized
            } else if out.is_empty() && content_len == 0 {
                LineOutcome::Eof
            } else {
                LineOutcome::Line(out)
            });
        }
        match chunk.iter().position(|&b| b == b'\n') {
            Some(pos) => {
                content_len += pos;
                if content_len >= MAX_LINE_BYTES {
                    oversized = true;
                }
                if !oversized {
                    out.extend_from_slice(&chunk[..pos]);
                }
                reader.consume(pos + 1);
                return Ok(if oversized {
                    LineOutcome::Oversized
                } else {
                    LineOutcome::Line(out)
                });
            }
            None => {
                let len = chunk.len();
                content_len += len;
                if content_len >= MAX_LINE_BYTES {
                    oversized = true;
                    out.clear();
                } else {
                    out.extend_from_slice(chunk);
                }
                reader.consume(len);
            }
        }
    }
}

/// Run the guard until stdin reaches EOF, then shut the duplex
/// write side down: a split write half signals end-of-input to the
/// SDK service only through an explicit shutdown, never by being
/// dropped (both halves share ownership of the stream).
pub async fn run(
    stdin: Stdin,
    mut to_server: WriteHalf<DuplexStream>,
    stdout: SharedStdout,
    ordering: Arc<Ordering>,
) -> std::io::Result<()> {
    let result = forward_loop(stdin, &mut to_server, &stdout, &ordering).await;
    let _ = to_server.shutdown().await;
    result
}

async fn forward_loop(
    stdin: Stdin,
    to_server: &mut WriteHalf<DuplexStream>,
    stdout: &SharedStdout,
    ordering: &Ordering,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stdin);
    loop {
        match next_line(&mut reader).await? {
            LineOutcome::Eof => return Ok(()),
            LineOutcome::Oversized => {
                ordering.wait_drained().await;
                write_frame(
                    stdout,
                    &error_frame(
                        Value::Null,
                        PARSE_ERROR,
                        &format!("frame exceeds the {MAX_LINE_BYTES}-byte MCP cap"),
                    ),
                )
                .await;
            }
            LineOutcome::Line(bytes) => match classify(&bytes) {
                Action::Drop => {}
                Action::Respond(frame) => {
                    ordering.wait_drained().await;
                    write_frame(stdout, &frame).await;
                }
                Action::Forward(frame) => {
                    if let Some(id) = frame.get("id").cloned() {
                        ordering.track(id).await;
                    }
                    let mut line = serde_json::to_string(&frame).unwrap_or_default();
                    line.push('\n');
                    to_server.write_all(line.as_bytes()).await?;
                    to_server.flush().await?;
                }
            },
        }
    }
}

/// Copy SDK responses from the duplex to stdout, one line at a time,
/// marking each answered request id complete for the guard's
/// ordering wait.
pub async fn pump(
    mut from_server: ReadHalf<DuplexStream>,
    stdout: SharedStdout,
    ordering: Arc<Ordering>,
) {
    let mut reader = BufReader::new(&mut from_server);
    let mut line: Vec<u8> = Vec::new();
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line).await {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                write_bytes(&stdout, &line).await;
                if let Ok(frame) = serde_json::from_slice::<Value>(&line)
                    && let Some(id) = frame.get("id")
                {
                    ordering.complete(id).await;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classify_str(s: &str) -> Action {
        classify(s.as_bytes())
    }

    #[test]
    fn ok_blank_lines_and_notifications_drop() {
        assert_eq!(classify_str("  \n"), Action::Drop);
        assert_eq!(
            classify_str("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}"),
            Action::Drop
        );
        // Even a notification-shaped initialize is a notification.
        assert_eq!(
            classify_str("{\"jsonrpc\":\"2.0\",\"method\":\"initialize\",\"params\":{}}"),
            Action::Drop
        );
        // A notification-shaped tools/call drops unexecuted.
        assert_eq!(
            classify_str(
                "{\"jsonrpc\":\"2.0\",\"method\":\"tools/call\",\"params\":{\"name\":\"tackle_undo\"}}"
            ),
            Action::Drop
        );
    }

    #[test]
    fn ok_framing_errors_are_typed() {
        match classify_str("this is not json") {
            Action::Respond(f) => {
                assert_eq!(f["error"]["code"], PARSE_ERROR);
                assert_eq!(f["id"], Value::Null);
                let message = f["error"]["message"].as_str().expect("message");
                assert!(message.starts_with("parse error: "), "{message}");
            }
            other => panic!("expected respond, got {other:?}"),
        }
        match classify_str("[1,2,3]") {
            Action::Respond(f) => assert_eq!(f["error"]["code"], INVALID_REQUEST),
            other => panic!("expected respond, got {other:?}"),
        }
    }

    #[test]
    fn adv_initialize_is_refused_with_supported_versions() {
        let frame = "{\"id\":7,\"jsonrpc\":\"2.0\",\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2024-11-05\"}}";
        match classify_str(frame) {
            Action::Respond(f) => {
                assert_eq!(f["id"], 7);
                assert_eq!(f["error"]["code"], UNSUPPORTED_PROTOCOL_VERSION);
                assert_eq!(f["error"]["data"]["requested"], "2024-11-05");
                assert_eq!(f["error"]["data"]["supported"], json!(["2026-07-28"]));
            }
            other => panic!("expected respond, got {other:?}"),
        }
    }

    #[test]
    fn adv_read_without_uri_is_refused_at_the_guard() {
        for frame in [
            "{\"id\":8,\"jsonrpc\":\"2.0\",\"method\":\"resources/read\"}",
            "{\"id\":8,\"jsonrpc\":\"2.0\",\"method\":\"resources/read\",\"params\":{}}",
            "{\"id\":8,\"jsonrpc\":\"2.0\",\"method\":\"resources/read\",\"params\":{\"uri\":7}}",
        ] {
            match classify_str(frame) {
                Action::Respond(f) => {
                    assert_eq!(f["id"], 8);
                    assert_eq!(f["error"]["code"], INVALID_PARAMS);
                    assert_eq!(f["error"]["message"], "resources/read requires a uri");
                }
                other => panic!("expected respond, got {other:?}"),
            }
        }
    }

    #[test]
    fn adv_unknown_methods_are_refused_by_name() {
        match classify_str("{\"id\":1,\"jsonrpc\":\"2.0\",\"method\":\"prompts/list\"}") {
            Action::Respond(f) => {
                assert_eq!(f["error"]["code"], METHOD_NOT_FOUND);
                assert_eq!(
                    f["error"]["message"],
                    "method not supported by tackle: prompts/list"
                );
            }
            other => panic!("expected respond, got {other:?}"),
        }
    }

    #[test]
    fn ok_supported_methods_forward_normalized() {
        match classify_str("{\"id\":2,\"jsonrpc\":\"2.0\",\"method\":\"tools/list\"}") {
            Action::Forward(f) => assert_eq!(f["params"], json!({})),
            other => panic!("expected forward, got {other:?}"),
        }
        match classify_str(
            "{\"id\":3,\"jsonrpc\":\"2.0\",\"method\":\"resources/read\",\"params\":{\"uri\":\"tackle://editor/state\"}}",
        ) {
            Action::Forward(f) => assert_eq!(f["params"]["uri"], "tackle://editor/state"),
            other => panic!("expected forward, got {other:?}"),
        }
        match classify_str(
            "{\"id\":4,\"jsonrpc\":\"2.0\",\"method\":\"tools/call\",\"params\":{\"name\":\"tackle_console\",\"arguments\":5}}",
        ) {
            Action::Forward(f) => assert_eq!(f["params"]["arguments"], json!({})),
            other => panic!("expected forward, got {other:?}"),
        }
    }
}
