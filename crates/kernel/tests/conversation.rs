use kernel::Library;
use serde_json::{Value, json};

fn capture(
    library: &mut Library,
    request_id: &str,
    messages: Value,
    links: Value,
) -> kernel::Result<Value> {
    library.operate(
        "capture",
        json!({
            "client_id": "conversation-test", "request_id": request_id, "actor_kind": "integration",
            "kind": "conversation", "host": "omp", "profile": "home", "session_id": "session",
            "messages": messages, "links": links
        }),
    )
}

fn resolve(library: &mut Library, external_id: &str) -> Value {
    library.operate("resolve", json!({
        "adapter": "omp", "origin_namespace": "[\"home\",\"session\"]", "external_id": external_id
    })).unwrap()["items"].clone()
}

#[test]
fn overlapping_branches_share_only_their_approved_ancestors() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path()).unwrap();
    let root = json!({"entry_id":"question", "role":"user", "text":"Question", "gap":false});
    let left = capture(
        &mut library,
        "left",
        json!([root, {
            "entry_id":"left", "parent_key":"hidden", "role":"assistant", "model":"Left model",
            "text":"Left answer", "gap":true
        }]),
        json!([]),
    )
    .unwrap();
    assert_eq!(resolve(&mut library, "right"), json!([]));
    assert_eq!(resolve(&mut library, "hidden"), json!([]));

    let right = capture(
        &mut library,
        "right",
        json!([root, {
            "entry_id":"right", "parent_key":"question", "role":"assistant", "model":"Right model",
            "text":"Right answer", "gap":false
        }]),
        json!([]),
    )
    .unwrap();
    assert_eq!(left["id"], right["id"]);
    assert_eq!(left["message_ids"][0], right["message_ids"][0]);
    assert_ne!(left["message_ids"][1], right["message_ids"][1]);

    let question = library
        .operate("read", json!({"id":left["message_ids"][0]}))
        .unwrap();
    let answer = library
        .operate("read", json!({"id":left["message_ids"][1]}))
        .unwrap();
    assert_eq!(question["attribution"]["kind"], "human");
    assert_eq!(answer["attribution"]["kind"], "model");
    assert_eq!(answer["attribution"]["model"], "Left model");
    assert_ne!(question["author"], answer["author"]);

    let thread = library.operate("read", json!({"id":left["id"]})).unwrap();
    let messages = thread["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    for (entry, gap) in [("left", true), ("right", false)] {
        let answer = messages.iter().find(|m| m["entry_id"] == entry).unwrap();
        assert_eq!(answer["ancestor_id"], left["message_ids"][0]);
        assert_eq!(answer["gap"], gap);
    }
}

#[test]
fn sibling_entries_with_an_omitted_common_parent_are_not_one_branch() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path()).unwrap();
    let err = capture(&mut library, "siblings", json!([
        {"entry_id":"left", "parent_key":"omitted", "role":"assistant", "text":"Left", "gap":true},
        {"entry_id":"right", "parent_key":"omitted", "role":"assistant", "text":"Right", "gap":true}
    ]), json!([])).unwrap_err();
    assert_eq!(err.code(), "invalid_input");
    assert_eq!(resolve(&mut library, "left"), json!([]));
}

#[test]
fn partial_identity_reuses_exact_payload_but_rejects_changed_text_or_span() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path()).unwrap();
    let partial = json!({"entry_id":"answer", "role":"assistant", "text":"café", "gap":false,
        "selection_key":"excerpt", "span":{"start_byte":6,"end_byte":11}});
    let first = capture(&mut library, "first", json!([partial]), json!([])).unwrap();
    let replay = capture(&mut library, "exact", json!([partial]), json!([])).unwrap();
    assert_eq!(first["message_ids"], replay["message_ids"]);
    assert_eq!(first["revision_id"], replay["revision_id"]);
    let full = capture(
        &mut library,
        "full",
        json!([{
            "entry_id":"answer", "role":"assistant", "text":"Drink café tomorrow", "gap":false
        }]),
        json!([]),
    )
    .unwrap();
    assert_ne!(first["message_ids"], full["message_ids"]);

    for (request, field, value) in [
        ("changed-text", "text", json!("changed")),
        (
            "changed-span",
            "span",
            json!({"start_byte":7,"end_byte":12}),
        ),
    ] {
        let mut changed = partial.clone();
        changed[field] = value;
        let err = capture(&mut library, request, json!([changed]), json!([])).unwrap_err();
        assert_eq!(err.code(), "conflict");
    }
    assert_eq!(
        resolve(&mut library, "[\"answer\",\"excerpt\"]")[0]["id"],
        first["message_ids"][0]
    );
    assert_eq!(
        resolve(&mut library, "answer")[0]["id"],
        full["message_ids"][0]
    );
}

#[test]
fn invalid_link_rolls_back_context_messages_external_refs_and_earlier_links() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path()).unwrap();
    let target = library
        .operate(
            "create",
            json!({"client_id":"human", "request_id":"concept",
        "kind":"concept", "title":"Explicit target"}),
        )
        .unwrap();
    let message =
        json!({"entry_id":"question", "role":"user", "text":"Rollback sentinel", "gap":false});
    let valid_link = json!({"index":0, "target":target["id"], "predicate":"about"});
    let invalid_link = json!({"index":0, "target":target["id"], "predicate":"not_a_predicate"});
    assert!(
        capture(
            &mut library,
            "linked",
            json!([message]),
            json!([valid_link, invalid_link])
        )
        .is_err()
    );
    assert_eq!(resolve(&mut library, "question"), json!([]));
    let matches = library
        .operate("search", json!({"text":"sentinel"}))
        .unwrap();
    assert_eq!(matches["items"], json!([]));
    let threads = library
        .operate("search", json!({"kind":"conversation"}))
        .unwrap();
    assert_eq!(threads["items"], json!([]));
    let edges = library
        .operate(
            "connections",
            json!({"id":target["id"], "include_proposed":true}),
        )
        .unwrap();
    assert_eq!(edges["items"], json!([]));

    let saved = capture(
        &mut library,
        "linked",
        json!([message]),
        json!([valid_link]),
    )
    .unwrap();
    let edges = library
        .operate(
            "connections",
            json!({"id":saved["message_ids"][0], "include_proposed":true}),
        )
        .unwrap();
    assert!(edges["items"].as_array().unwrap().iter().any(|edge| {
        edge["predicate"] == "about"
            && edge["target"] == target["id"]
            && edge["review_state"] == "proposed"
    }));
}

#[test]
fn raw_fields_and_nonvisible_roles_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path()).unwrap();
    let mut message = json!({"entry_id":"question", "role":"user", "text":"Approved", "gap":false,
        "reasoning":"Private sentinel"});
    let err = capture(&mut library, "hidden-field", json!([message]), json!([])).unwrap_err();
    assert_eq!(err.code(), "invalid_input");
    message.as_object_mut().unwrap().remove("reasoning");
    message["role"] = json!("tool");
    let err = capture(&mut library, "hidden-role", json!([message]), json!([])).unwrap_err();
    assert_eq!(err.code(), "invalid_input");
    assert_eq!(resolve(&mut library, "question"), json!([]));
}
