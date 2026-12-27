mod common;

use common::{invoke, request, success};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::Output;

const FORBIDDEN: &str = "FORBIDDEN_SESSION_SENTINEL";
const QUESTION: &str = "Why does the resolver keep the old address?";
const FIRST: &str = "The cached response is valid until its TTL expires.";
const SIBLING: &str = "The sibling hypothesis is a resolver override.";

fn failure(output: Output, code: &str) {
    for stream in [&output.stdout, &output.stderr] {
        assert!(!String::from_utf8_lossy(stream).contains(FORBIDDEN));
    }
    common::failure(output, code);
}

fn call(library: &Path, op: &str, input: Value) -> Value {
    success(request(library, op, input))
}

fn approved(request_id: &str, messages: Value) -> Value {
    json!({
        "client_id": "capture-adapter", "request_id": request_id, "actor_kind": "integration",
        "kind": "conversation", "host": "omp", "profile": "personal", "session_id": "fork",
        "messages": messages
    })
}

fn question() -> Value {
    json!({"entry_id": "question", "parent_key": "root", "role": "user", "text": QUESTION, "gap": true})
}

fn answer(entry: &str, text: &str) -> Value {
    json!({"entry_id": entry, "parent_key": "question", "role": "assistant", "text": text, "gap": false})
}

fn items(result: &Value) -> &[Value] {
    result["items"].as_array().unwrap()
}

fn search(library: &Path, text: &str) -> Value {
    call(library, "search", json!({"text": text, "kind": "message"}))
}

fn resolve(library: &Path, host: &str, profile: &str, session: &str, key: &str) -> Value {
    call(
        library,
        "resolve",
        json!({
            "adapter": host, "origin_namespace": json!([profile, session]).to_string(), "external_id": key
        }),
    )
}

fn export(library: &Path, dest: &Path, format: &str) -> String {
    success(invoke(
        library,
        &[
            "export",
            "--dest",
            dest.to_str().unwrap(),
            "--format",
            format,
        ],
        b"",
    ));
    fn contents(path: &Path, text: &mut String) {
        for entry in fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                contents(&entry.path(), text);
            } else {
                text.push_str(&entry.file_name().to_string_lossy());
                text.push('\n');
                text.push_str(&fs::read_to_string(entry.path()).unwrap());
                text.push('\n');
            }
        }
    }
    let mut text = String::new();
    contents(dest, &mut text);
    assert!(!text.is_empty());
    text
}

#[test]
fn cancellation_and_hidden_fields_do_not_cross_the_approval_boundary() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("library");
    success(invoke(&library, &["init"], b""));

    // A canceled preview submits no approved JSON. Closing stdin must not create anything.
    failure(
        invoke(&library, &["capture", "--json"], b""),
        "invalid_input",
    );
    let first = approved("first", json!([question(), answer("answer-a", FIRST)]));
    for (field, nested) in [
        ("hidden_metadata", false),
        ("reasoning", true),
        ("tool_result", true),
    ] {
        let mut rejected = first.clone();
        let target = if nested {
            &mut rejected["messages"][1]
        } else {
            &mut rejected
        };
        target[field] = json!(FORBIDDEN);
        failure(request(&library, "capture", rejected), "invalid_input");
    }
    assert!(items(&call(&library, "search", json!({"kind": "conversation"}))).is_empty());
    assert!(items(&search(&library, "resolver")).is_empty());
    assert!(items(&resolve(&library, "omp", "personal", "fork", "question")).is_empty());
    let before = export(&library, &temp.path().join("before"), "jsonl");
    for absent in [QUESTION, FIRST, SIBLING, FORBIDDEN] {
        assert!(
            !before.contains(absent),
            "unapproved content exported: {absent}"
        );
    }

    // The rejected attempts must not have consumed the request ID.
    let saved = call(&library, "capture", first);
    assert_eq!(saved["message_ids"].as_array().unwrap().len(), 2);
    for format in ["jsonl", "markdown"] {
        let exported = export(&library, &temp.path().join(format), format);
        if format == "jsonl" {
            assert!(exported.contains(QUESTION));
            assert!(exported.contains(FIRST));
        }
        for absent in [FORBIDDEN, SIBLING, "answer-b"] {
            assert!(
                !exported.contains(absent),
                "unselected content in {format}: {absent}"
            );
        }
    }
    assert!(items(&search(&library, "hypothesis")).is_empty());
    assert!(items(&search(&library, FORBIDDEN)).is_empty());
}

#[test]
fn overlapping_branches_reuse_entries_and_conflicts_roll_back_the_batch() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("library");
    success(invoke(&library, &["init"], b""));
    let first = approved("first", json!([question(), answer("answer-a", FIRST)]));
    let saved = call(&library, "capture", first.clone());
    assert_eq!(call(&library, "capture", first), saved);
    let shared = &saved["message_ids"][0];
    let conversation_id = &saved["conversation_id"];
    let second = call(
        &library,
        "capture",
        approved("second", json!([question(), answer("answer-b", SIBLING)])),
    );
    assert_eq!(second["conversation_id"], *conversation_id);
    assert_eq!(second["message_ids"][0], *shared);
    let branch_a = &saved["message_ids"][1];
    let branch_b = &second["message_ids"][1];
    assert_ne!(branch_a, branch_b);

    let before = call(&library, "read", json!({"id": conversation_id}));
    let messages = before["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    for (id, text, gap, ancestor) in [
        (shared, QUESTION, true, &Value::Null),
        (branch_a, FIRST, false, shared),
        (branch_b, SIBLING, false, shared),
    ] {
        let message = messages
            .iter()
            .find(|message| &message["id"] == id)
            .unwrap();
        assert_eq!(message["content"], text);
        assert_eq!(message["gap"], gap);
        assert_eq!(message["ancestor_id"], *ancestor);
    }

    let mut changed = question();
    changed["text"] = json!("Mutated question that was already captured");
    failure(
        request(
            &library,
            "capture",
            approved(
                "conflicting",
                json!([
                    {"entry_id": "uncommitted", "role": "user", "text": "Uncommitted batch text", "gap": false}, changed
                ]),
            ),
        ),
        "conflict",
    );
    assert_eq!(
        call(&library, "read", json!({"id": conversation_id})),
        before
    );
    assert!(items(&search(&library, "Uncommitted")).is_empty());
    assert!(items(&resolve(&library, "omp", "personal", "fork", "uncommitted")).is_empty());
    let hits = search(&library, "TTL");
    assert_eq!(items(&hits).len(), 1);
    assert_eq!(items(&hits)[0]["id"], *branch_a);
}

#[test]
fn external_keys_are_scoped_by_host_profile_session_and_selection() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("library");
    success(invoke(&library, &["init"], b""));
    let mut ids = std::collections::HashSet::new();
    for (i, (host, profile, session)) in [
        ("omp", "personal", "fork"),
        ("pi", "personal", "fork"),
        ("omp", "work", "fork"),
        ("omp", "personal", "other"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut capture = approved(&format!("scope-{i}"), json!([question()]));
        capture["host"] = json!(host);
        capture["profile"] = json!(profile);
        capture["session_id"] = json!(session);
        capture["messages"][0]["text"] = json!(format!("Different text in scope {i}"));
        let result = call(&library, "capture", capture);
        let id = &result["message_ids"][0];
        assert!(ids.insert(id.as_str().unwrap().to_owned()));
        let matches = resolve(&library, host, profile, session, "question");
        assert_eq!(items(&matches).len(), 1);
        assert_eq!(items(&matches)[0]["id"], *id);
    }
    let partial = call(
        &library,
        "capture",
        approved(
            "partial",
            json!([{
                "entry_id": "question", "parent_key": "root", "role": "user", "text": "Different",
                "gap": true, "selection_key": "head", "span": {"start_byte": 0, "end_byte": 9}
            }]),
        ),
    );
    let id = &partial["message_ids"][0];
    assert!(!ids.contains(id.as_str().unwrap()));
    let key = json!(["question", "head"]).to_string();
    let matches = resolve(&library, "omp", "personal", "fork", &key);
    assert_eq!(items(&matches).len(), 1);
    assert_eq!(items(&matches)[0]["id"], *id);
}

#[test]
fn integration_cannot_directly_accept_a_relation() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("library");
    success(invoke(&library, &["init"], b""));
    let subject = call(
        &library,
        "create",
        json!({"client_id": "reader", "request_id": "note", "kind": "note", "text": "Cache notes"}),
    );
    let target = call(
        &library,
        "create",
        json!({"client_id": "reader", "request_id": "topic", "kind": "concept", "title": "DNS caching"}),
    );
    let mut assertion = json!({
        "client_id": "capture-adapter", "request_id": "direct-accept", "actor_kind": "integration",
        "subject": subject["id"], "predicate": "about", "target": target["id"], "review_state": "accepted"
    });
    failure(
        request(&library, "relate", assertion.clone()),
        "invalid_input",
    );

    assertion["request_id"] = json!("proposal");
    assertion["review_state"] = json!("proposed");
    let proposal = call(&library, "relate", assertion);
    assert_eq!(proposal["review_state"], "proposed");

    failure(
        request(
            &library,
            "update",
            json!({
                "client_id": "capture-adapter", "request_id": "accept-proposal", "actor_kind": "integration",
                "action": "accept", "id": proposal["id"], "expected_version": proposal["version"]
            }),
        ),
        "invalid_input",
    );
    let links = call(
        &library,
        "connections",
        json!({"id": subject["id"], "basis": "authored", "include_proposed": true}),
    );
    assert_eq!(items(&links).len(), 1);
    assert_eq!(items(&links)[0]["id"], proposal["id"]);
    assert_eq!(items(&links)[0]["review_state"], "proposed");
}

#[test]
fn one_hop_preserves_review_state_and_pinned_message_evidence_after_a_stale_edit() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("library");
    success(invoke(&library, &["init"], b""));
    let saved = call(
        &library,
        "capture",
        approved(
            "conversation",
            json!([question(), answer("answer-a", FIRST)]),
        ),
    );
    let message_id = &saved["message_ids"][1];
    let message = call(&library, "read", json!({"id": message_id}));
    let note = call(
        &library,
        "create",
        json!({
            "client_id": "reader", "request_id": "note", "kind": "note", "title": "Cache notes", "text": "My explanation."
        }),
    );
    let topic = call(
        &library,
        "create",
        json!({
            "client_id": "reader", "request_id": "topic", "kind": "concept", "title": "DNS caching"
        }),
    );
    let note_id = &note["id"];
    let evidence = json!({"revision_id": message["revision_id"], "stance": "supports"});
    let edge = call(
        &library,
        "relate",
        json!({
            "client_id": "capture-adapter", "request_id": "proposal", "actor_kind": "integration",
            "review_state": "proposed", "subject": note_id, "predicate": "derived_from",
            "target": message_id, "evidence": [evidence]
        }),
    );
    assert_eq!(edge["review_state"], "proposed");
    call(
        &library,
        "relate",
        json!({
            "client_id": "reader", "request_id": "topic-link", "subject": note_id, "predicate": "about", "target": topic["id"]
        }),
    );
    let connections = json!({"id": message_id, "basis": "authored"});
    assert!(items(&call(&library, "connections", connections.clone())).is_empty());
    let proposals = call(
        &library,
        "connections",
        json!({
            "id": message_id, "basis": "authored", "include_proposed": true
        }),
    );
    assert_eq!(items(&proposals).len(), 1);
    assert_eq!(items(&proposals)[0]["id"], edge["id"]);
    assert_eq!(items(&proposals)[0]["review_state"], "proposed");
    call(
        &library,
        "update",
        json!({
            "client_id": "reader", "request_id": "accept", "action": "accept", "id": edge["id"], "expected_version": edge["version"]
        }),
    );

    call(
        &library,
        "update",
        json!({
            "client_id": "reader", "request_id": "edit", "action": "edit", "id": note_id,
            "expected_version": note["version"], "title": "Revised cache notes"
        }),
    );
    failure(
        request(
            &library,
            "update",
            json!({
                "client_id": "reader", "request_id": "stale-edit", "action": "edit", "id": note_id,
                "expected_version": note["version"], "title": "Stale edit should not win"
            }),
        ),
        "conflict",
    );
    assert_eq!(
        call(&library, "read", json!({"id": note_id}))["title"],
        "Revised cache notes"
    );

    let result = call(&library, "connections", connections);
    assert_eq!(
        items(&result).len(),
        1,
        "must not follow the note's link to the topic"
    );
    let link = &items(&result)[0];
    assert_eq!(link["id"], edge["id"]);
    assert_eq!(link["subject"], *note_id);
    assert_eq!(link["target"], *message_id);
    assert_eq!(link["predicate"], "derived_from");
    assert_eq!(link["basis"], "authored");
    assert_eq!(link["review_state"], "accepted");
    assert_eq!(link["evidence"][0]["revision_id"], evidence["revision_id"]);
    assert_eq!(link["evidence"][0]["stance"], "supports");
    let pinned = call(
        &library,
        "read",
        json!({"id": message_id, "revision_id": evidence["revision_id"]}),
    );
    assert_eq!(pinned["content"], FIRST);
}
