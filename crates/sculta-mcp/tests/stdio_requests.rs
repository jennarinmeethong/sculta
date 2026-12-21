//! JSON-RPC framing over the real binary.

use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn a_request_that_is_not_an_object_gets_an_error() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sculta-mcp"))
        .env_remove("SCULTA_MCP_ROOT")
        .env_remove("SCULTA_MCP_LOG")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn sculta-mcp");
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(format!("[{ping}]\n7\n{ping}\n").as_bytes())
        .expect("write requests");
    let out = child.wait_with_output().expect("wait for sculta-mcp");
    let replies: Vec<serde_json::Value> = String::from_utf8(out.stdout)
        .expect("utf-8 output")
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON-RPC response"))
        .collect();
    assert_eq!(replies.len(), 3);
    for refused in &replies[..2] {
        assert!(refused["id"].is_null());
        assert_eq!(refused["error"]["code"], -32600);
    }
    assert_eq!(replies[2]["id"], 1);
}

#[test]
fn a_cancelled_eval_changes_nothing_and_gets_no_response() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sculta-mcp"))
        .env_remove("SCULTA_MCP_ROOT")
        .env_remove("SCULTA_MCP_LOG")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn sculta-mcp");
    // Hundreds of overlapping unions: long enough that the cancel arrives first.
    let requests = concat!(
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"eval","arguments":{"code":"a = sphere(1, segs=96) | array(200, (0.1,0,0))"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":2}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"inspect","arguments":{}}}"#,
        "\n",
    );
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(requests.as_bytes())
        .expect("write requests");
    let out = child.wait_with_output().expect("wait for sculta-mcp");
    let text = String::from_utf8(out.stdout).expect("utf-8 output");
    let replies: Vec<serde_json::Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON-RPC response"))
        .collect();
    assert_eq!(replies.len(), 1, "{text}");
    assert_eq!(replies[0]["id"], 3);
    assert!(!text.contains("- a:"), "{text}");
}
