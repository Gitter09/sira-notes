mod common;

use common::{cli, failure, request, success};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Stdio};

struct Rpc(Child, Option<ChildStdin>, BufReader<ChildStdout>);

impl Rpc {
    fn start(path: &Path) -> Self {
        let mut child = cli(path).arg("mcp").stdin(Stdio::piped()).spawn().unwrap();
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self(child, stdin, stdout)
    }

    fn send(&mut self, line: &str) {
        writeln!(self.1.as_mut().unwrap(), "{line}").unwrap();
    }

    fn receive(&mut self) -> Value {
        let mut line = String::new();
        assert_ne!(self.2.read_line(&mut line).unwrap(), 0, "MCP closed stdout");
        serde_json::from_str(&line).unwrap()
    }

    fn request(&mut self, id: i64, method: &str, params: Value) -> Value {
        self.send(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}).to_string());
        let reply = self.receive();
        assert_eq!(reply["jsonrpc"], "2.0");
        assert_eq!(reply["id"], id);
        reply
    }

    fn initialize(&mut self) {
        let reply = self.request(
            1,
            "initialize",
            json!({
                "protocolVersion":"2025-11-25", "capabilities":{},
                "clientInfo":{"name":"integration-test", "version":"1"}
            }),
        );
        assert_eq!(reply["result"]["protocolVersion"], "2025-11-25");
        assert!(reply["result"]["capabilities"]["tools"].is_object());
        self.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    }

    fn call(&mut self, id: i64, name: &str, arguments: Value) -> Value {
        self.request(id, "tools/call", json!({"name":name,"arguments":arguments}))["result"].clone()
    }

    fn close(&mut self) {
        drop(self.1.take());
        let mut stderr = String::new();
        std::io::Read::read_to_string(&mut self.0.stderr.take().unwrap(), &mut stderr).unwrap();
        assert!(self.0.wait().unwrap().success());
        assert!(stderr.is_empty(), "MCP unexpectedly logged a diagnostic");
    }
}

impl Drop for Rpc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn stdio_reads_the_pinned_library_and_rejects_unauthorized_calls() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("library");
    assert!(cli(&path).arg("init").output().unwrap().status.success());
    let created = success(request(
        &path,
        "create",
        json!({
            "kind":"concept", "title":"Disposable DNS concept", "client_id":"test", "request_id":"create-1"
        }),
    ));
    let id = &created["id"];
    assert!(id.is_string());

    let mut rpc = Rpc::start(&path);
    rpc.initialize();
    let list = rpc.request(2, "tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    let names: Vec<_> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "knowledge_read",
            "knowledge_history",
            "knowledge_search",
            "knowledge_resolve",
            "knowledge_connections"
        ]
    );
    assert!(
        tools
            .iter()
            .all(|tool| tool["inputSchema"]["additionalProperties"] == false
                && tool["outputSchema"]["type"] == "object")
    );

    let read = rpc.call(3, "knowledge_read", json!({"id":id}));
    let local_read = success(request(&path, "read", json!({"id":id})));
    assert_eq!(read["structuredContent"], local_read);
    assert_eq!(read["structuredContent"]["title"], "Disposable DNS concept");
    let found = rpc.call(4, "knowledge_search", json!({"text":"Disposable DNS"}));
    assert!(
        found["structuredContent"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| &item["id"] == id)
    );

    for (number, name, args) in [
        (
            5,
            "knowledge_update",
            json!({"id":id,"title":"must not change"}),
        ),
        (6, "knowledge_export", json!({"dest":"secret-sentinel"})),
        (
            7,
            "knowledge_read",
            json!({"id":id,"path":"secret-sentinel"}),
        ),
        (8, "knowledge_search", json!({"sql":"secret-sentinel"})),
    ] {
        let error = rpc.call(number, name, args);
        assert_eq!(error["isError"], true);
        assert_eq!(error["structuredContent"]["error"]["code"], "forbidden");
        assert!(!error.to_string().contains("secret-sentinel"));
    }
    let history = rpc.call(9, "knowledge_history", json!({"id":id}));
    assert_eq!(
        history["structuredContent"]["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    rpc.close();
}

#[test]
fn malformed_rpc_and_stale_writes_do_not_expose_input() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("library");
    assert!(cli(&path).arg("init").output().unwrap().status.success());
    let note = success(request(
        &path,
        "create",
        json!({
            "kind":"note", "text":"First version", "client_id":"test", "request_id":"1"
        }),
    ));
    let id = &note["id"];
    success(request(
        &path,
        "update",
        json!({
            "action":"edit", "id":id, "expected_version":1, "title":"Second version", "client_id":"test", "request_id":"2"
        }),
    ));
    let stale = failure(
        request(
            &path,
            "update",
            json!({
                "action":"edit", "id":id, "expected_version":1, "title":"secret-sentinel", "client_id":"test", "request_id":"3"
            }),
        ),
        "conflict",
    );
    assert!(!stale.to_string().contains("secret-sentinel"));

    let mut rpc = Rpc::start(&path);
    assert_eq!(
        rpc.request(0, "tools/list", json!({}))["error"]["code"],
        -32002
    );
    rpc.initialize();
    rpc.send(r#"{"secret-sentinel": "#);
    let parse_error = rpc.receive();
    assert_eq!(parse_error["error"]["code"], -32700);
    assert!(parse_error["id"].is_null());
    assert!(!parse_error.to_string().contains("secret-sentinel"));
    let invalid = rpc.call(2, "knowledge_read", json!({"id":["secret-sentinel"]}));
    assert_eq!(
        invalid["structuredContent"]["error"]["code"],
        "invalid_input"
    );
    assert!(!invalid.to_string().contains("secret-sentinel"));
    let unknown = rpc.request(3, "secret-sentinel", json!({}));
    assert_eq!(unknown["error"]["code"], -32601);
    assert!(!unknown.to_string().contains("secret-sentinel"));
    let read = rpc.call(4, "knowledge_read", json!({"id":id}));
    assert_eq!(read["structuredContent"]["title"], "Second version");
    assert_eq!(read["structuredContent"]["version"], 2);
    rpc.close();
}

#[test]
fn mcp_refuses_to_upgrade_a_library_at_startup() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("library");
    assert!(cli(&path).arg("init").output().unwrap().status.success());

    let db = path.join("library.sqlite3");
    let mut bytes = std::fs::read(&db).unwrap();
    // SQLite stores PRAGMA user_version as a big-endian integer at offset 60.
    // Simulate an older on-disk version without linking another SQLite client.
    bytes[60..64].copy_from_slice(&2_u32.to_be_bytes());
    std::fs::write(&db, &bytes).unwrap();

    let out = cli(&path).arg("mcp").output().unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert_eq!(
        std::str::from_utf8(&out.stderr).unwrap().trim(),
        "unsupported_version: Unsupported data version."
    );
    assert_eq!(std::fs::read(&db).unwrap(), bytes);
    assert_eq!(
        tmp.path().read_dir().unwrap().count(),
        1,
        "MCP created a migration backup"
    );
}
