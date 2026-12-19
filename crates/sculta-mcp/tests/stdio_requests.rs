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
