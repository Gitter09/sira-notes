use kernel::{Library, Result};
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::Path;
use std::sync::LazyLock;

const PROTOCOL: &str = "2025-11-25";
const READ_TOOLS: [&str; 5] = ["read", "history", "search", "resolve", "connections"];

static TOOLS: LazyLock<[Value; READ_TOOLS.len()]> = LazyLock::new(|| READ_TOOLS.map(tool));

fn tool(op: &str) -> Value {
    let string = json!({"type": "string", "minLength": 1});
    let count = json!({"type": "integer", "minimum": 1});
    let limit = json!({"type": "integer", "minimum": 1, "maximum": 100});
    let boolean = json!({"type": "boolean"});
    let (description, required, properties) = match op {
        "read" => (
            "Read a saved object or a historical revision.",
            json!(["id"]),
            json!({"id": string, "revision_id": string,
                "offset": {"type": "integer", "minimum": 0}, "limit": limit}),
        ),
        "history" => (
            "List the revisions of a saved object.",
            json!(["id"]),
            json!({"id": string}),
        ),
        "search" => (
            "Search saved content by text, kind or Inbox status.",
            json!([]),
            json!({"text": {"type": "string"}, "kind": string, "inbox": boolean, "limit": limit,
                "type_id":string,"date_from":string,"date_to":string,"cursor":string,
                "property":{"type":"object","required":["property_id","value"],"properties":{"property_id":string,"value":{}},"additionalProperties":false}}),
        ),
        "resolve" => (
            "Find candidates by title or find an exact scoped external ID.",
            json!([]),
            json!({"title": string, "adapter": string, "origin_namespace": string, "external_id": string,"id":string,"survivor_id":string}),
        ),
        "connections" => (
            "Follow up to three hops with labeled paths and revision evidence.",
            json!(["id"]),
            json!({"id": string, "direction": {"enum": ["in", "out", "both"]},
                "predicate": string, "basis": {"enum": ["authored", "structural", "derived"]},
                "include_proposed": boolean, "limit": limit,"cursor":string,
                "depth":{"type":"integer","minimum":1,"maximum":3},"budget":{"type":"integer","minimum":1,"maximum":500}}),
        ),
        _ => unreachable!("read tools are allowlisted"),
    };
    let mut input = json!({"type": "object", "required": required, "properties": properties, "additionalProperties": false});
    if op == "resolve" {
        input["oneOf"] = json!([
            {"required": ["title"], "maxProperties": 1},
            {"required": ["id","survivor_id"], "maxProperties": 2},
            {"required": ["adapter", "origin_namespace", "external_id"], "maxProperties": 3},
        ]);
    }
    let output = if op == "read" {
        json!({"type": "object", "required": ["id", "kind", "revision_id", "version"], "properties": {
            "id": string, "kind": string, "revision_id": string, "version": count,
            "title": {"type": ["string", "null"]}, "content": {"type": ["string", "null"]},
            "author": string, "attribution": {"type": "object"},
        }})
    } else {
        json!({"type": "object", "required": ["items"], "properties": {
            "items": {"type": "array", "items": {"type": "object", "properties": {"id": string}}},
            "truncated": boolean,
        }})
    };
    json!({"name": format!("knowledge_{op}"), "description": description, "inputSchema": input,
        "outputSchema": output, "annotations": {"readOnlyHint": true}})
}

fn rpc_error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn tool_error(code: &str, message: &str) -> Value {
    json!({"isError": true, "content": [{"type": "text", "text": message}], "structuredContent": {
        "api_version": 1, "ok": false, "error": {"code": code, "message": message, "details": {}}
    }})
}

fn call(library: &mut Library, params: Option<Value>) -> Value {
    let invalid = || tool_error("invalid_input", "Invalid tool arguments.");
    let Some(Value::Object(mut params)) = params else {
        return invalid();
    };
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return invalid();
    };
    let Some(index) = READ_TOOLS
        .iter()
        .position(|op| name.strip_prefix("knowledge_") == Some(*op))
    else {
        return tool_error(
            "forbidden",
            "Tool is not available in this read-only server.",
        );
    };
    if params
        .keys()
        .any(|key| !matches!(key.as_str(), "name" | "arguments" | "_meta"))
    {
        return invalid();
    }
    let arguments = params.remove("arguments").unwrap_or_else(|| json!({}));
    let fields = &TOOLS[index]["inputSchema"]["properties"];
    let Some(args) = arguments.as_object() else {
        return invalid();
    };
    if args.keys().any(|key| fields.get(key.as_str()).is_none()) {
        return tool_error("forbidden", "Argument is not available for this tool.");
    }
    match library.operate(READ_TOOLS[index], arguments) {
        Ok(result) => json!({"isError": false, "structuredContent": result,
            "content": [{"type": "text", "text": result.to_string()}]}),
        Err(error) => tool_error(error.code(), super::diagnostic(error.code())),
    }
}

fn reply(library: &mut Library, initialized: &mut bool, line: &str) -> Option<Value> {
    let mut request = match kernel::parse_input(line) {
        Ok(value) => value,
        Err(_) => return Some(rpc_error(&Value::Null, -32700, "Parse error")),
    };
    let params = request
        .as_object_mut()
        .and_then(|request| request.remove("params"));
    let id = request.get("id");
    let method = request.get("method").and_then(Value::as_str);
    if request.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
        || method.is_none()
        || id.is_some_and(|id| !(id.is_string() || id.is_i64() || id.is_u64() || id.is_null()))
    {
        return Some(rpc_error(&Value::Null, -32600, "Invalid request"));
    }
    // Notifications (including notifications/initialized) never receive a reply.
    let id = id?;
    let invalid = || Some(rpc_error(id, -32602, "Invalid params"));
    let result = match method.unwrap() {
        "initialize" => {
            let Some(version) = params
                .as_ref()
                .and_then(|params| params.get("protocolVersion"))
                .and_then(Value::as_str)
            else {
                return invalid();
            };
            *initialized = true;
            let version = match version {
                "2025-06-18" | PROTOCOL => version,
                _ => PROTOCOL,
            };
            json!({"protocolVersion": version, "serverInfo": {"name": "knowledge", "version": env!("CARGO_PKG_VERSION")},
                "capabilities": {"tools": {}}})
        }
        "ping" => json!({}),
        "tools/list" | "tools/call" if !*initialized => {
            return Some(rpc_error(id, -32002, "Server not initialized"));
        }
        "tools/list" => {
            if params.is_some_and(|params| {
                params
                    .as_object()
                    .is_none_or(|params| params.keys().any(|key| key != "_meta"))
            }) {
                return invalid();
            }
            json!({"tools": &*TOOLS})
        }
        "tools/call" => call(library, params),
        _ => return Some(rpc_error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

pub(super) fn serve(path: &Path) -> Result<()> {
    let mut library = Library::open_read_only(path)?;
    let mut initialized = false;
    for line in io::stdin().lock().lines() {
        if let Some(reply) = reply(&mut library, &mut initialized, &line?) {
            super::write_reply(&reply)?;
        }
    }
    Ok(())
}
