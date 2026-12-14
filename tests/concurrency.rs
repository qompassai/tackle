//! Two concurrent tackle processes, both started on the default
//! bridge port with no per-process configuration: the second must
//! survive the collision on an ephemeral fallback port, publish the
//! port it actually holds, and both must answer the era handshake.
//!
//! Regression gate for the fixed-port collision (capability audit
//! G11): before the cure, the second process exited at startup with
//! `cannot bind 127.0.0.1:9770: Address already in use` and its MCP
//! surface was lost.

use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

const DEADLINE: Duration = Duration::from_secs(20);

/// The modern per-request metadata every frame carries.
const META: &str = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientInfo":{"name":"test","version":"0"},"io.modelcontextprotocol/clientCapabilities":{}}"#;

fn discover(id: u64) -> String {
    format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"server/discover","params":{{{META}}}}}"#)
}

/// Spawn the real binary with no port configuration at all: the
/// default port and the default resolution order apply.
fn spawn_default(state_dir: &Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_tackle"))
        .env_remove("TACKLE_PORT")
        .env("TACKLE_STATE_DIR", state_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn tackle")
}

/// The port the process published in its capability file, once the
/// file appears.
fn published_port(state_dir: &Path) -> u16 {
    let file = state_dir.join("capability").join("editor.json");
    let started = Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(&file) {
            let parsed: Value = serde_json::from_str(&text).expect("capability JSON");
            let port = parsed["port"].as_u64().expect("capability port");
            return u16::try_from(port).expect("capability port in range");
        }
        assert!(
            started.elapsed() <= DEADLINE,
            "no capability file at {} within {DEADLINE:?}",
            file.display()
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn finish(mut child: Child, requests: &[String]) -> Output {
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
    child.wait_with_output().expect("output")
}

fn by_id(output: &Output, id: u64) -> Value {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("stdout is JSON-RPC only"))
        .find(|response| response["id"] == id)
        .unwrap_or_else(|| panic!("no response with id {id}"))
}

fn assert_discover_answers(output: &Output) {
    let result = &by_id(output, 1)["result"];
    assert_eq!(
        result["supportedVersions"],
        serde_json::json!(["2026-07-28"])
    );
    let info = &result["_meta"]["io.modelcontextprotocol/serverInfo"];
    assert_eq!(info["name"], "tackle");
}

#[test]
fn ok_two_instances_coexist_on_the_default_port() {
    let state_a = tempfile::tempdir().expect("state a");
    let state_b = tempfile::tempdir().expect("state b");
    let first = spawn_default(state_a.path());
    let port_a = published_port(state_a.path());
    let mut second = spawn_default(state_b.path());
    let port_b = published_port(state_b.path());
    assert_ne!(
        port_a, port_b,
        "the second instance must not claim the first instance's port"
    );
    assert!(
        second.try_wait().expect("poll second").is_none(),
        "the second instance must survive the port collision"
    );
    let output_a = finish(first, &[discover(1)]);
    assert_discover_answers(&output_a);
    let output_b = finish(second, &[discover(1)]);
    assert_discover_answers(&output_b);
    let stderr_b = String::from_utf8_lossy(&output_b.stderr);
    assert!(
        stderr_b.contains("already in use"),
        "the second instance must log its fallback: {stderr_b}"
    );
}
