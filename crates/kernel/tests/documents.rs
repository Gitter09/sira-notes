use kernel::Library;
use serde_json::{Value, json};

fn write(library: &mut Library, op: &str, request: &str, mut body: Value) -> kernel::Result<Value> {
    body["client_id"] = json!("documents-test");
    body["request_id"] = json!(request);
    library.operate(op, body)
}

fn read(library: &mut Library, id: &Value, revision: Option<&Value>) -> Value {
    let mut body = json!({"id": id});
    if let Some(revision) = revision {
        body["revision_id"] = revision.clone();
    }
    library.operate("read", body).unwrap()
}

#[test]
fn nested_move_rejects_cycles_and_stale_destination_then_preserves_old_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = Library::init(dir.path()).unwrap();
    let left = write(
        &mut lib,
        "create",
        "left",
        json!({"kind":"note","text":"parent"}),
    )
    .unwrap();
    let right = write(
        &mut lib,
        "create",
        "right",
        json!({"kind":"note","text":"existing"}),
    )
    .unwrap();
    let insert = json!({"kind":"block","parent_id":left["block_id"],"position":1,"expected_version":1,"text":"child"});
    assert_eq!(
        write(&mut lib, "create", "bad-position", insert)
            .unwrap_err()
            .code(),
        "invalid_input"
    );
    let child = write(&mut lib, "create", "child", json!({"kind":"block","parent_id":left["block_id"],"position":0,"expected_version":1,"style":"list","text":"child"})).unwrap();
    let before = read(&mut lib, &left["id"], None);
    let mut movement = json!({"action":"move","id":left["block_id"],"expected_version":1,"parent_id":child["id"],"position":0,"from_version":2,"to_version":2});
    assert_eq!(
        write(&mut lib, "update", "cycle", movement.clone())
            .unwrap_err()
            .code(),
        "invalid_input"
    );
    movement["parent_id"] = right["id"].clone();
    assert_eq!(
        write(&mut lib, "update", "stale", movement.clone())
            .unwrap_err()
            .code(),
        "conflict"
    );
    assert_eq!(read(&mut lib, &left["id"], None), before);
    movement["to_version"] = json!(1);
    let moved = write(&mut lib, "update", "move", movement).unwrap();
    assert_eq!(moved["id"], left["block_id"]);
    let historical = read(&mut lib, &left["id"], Some(&before["revision_id"]));
    assert_eq!(historical["metadata"], before["metadata"]);
    assert_eq!(historical["blocks"][0]["content"], "parent");
    assert_eq!(historical["blocks"][1]["content"], "child");
    assert_eq!(read(&mut lib, &left["id"], None)["blocks"], json!([]));
    let destination = read(&mut lib, &right["id"], None);
    assert_eq!(
        destination["metadata"]["blocks"],
        json!([
            {"id":left["block_id"],"revision_id":moved["revision_id"],"parent_id":right["id"],"position":0,"style":"paragraph"},
            {"id":child["id"],"revision_id":child["revision_id"],"parent_id":left["block_id"],"position":0,"style":"list"},
            {"id":right["block_id"],"revision_id":right["block_revision_id"],"parent_id":right["id"],"position":1,"style":"paragraph"}
        ])
    );
}

#[test]
fn utf8_split_rebases_pinned_spans_without_rewriting_history() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = Library::init(dir.path()).unwrap();
    let concept = write(
        &mut lib,
        "create",
        "concept",
        json!({"kind":"concept","title":"target"}),
    )
    .unwrap();
    let mut note = json!({"kind":"note","text":"é猫!","refs":[{"start_byte":1,"end_byte":5,"target_id":concept["id"],"pinned_revision":concept["revision_id"]}]});
    assert_eq!(
        write(&mut lib, "create", "bad-span", note.clone())
            .unwrap_err()
            .code(),
        "invalid_input"
    );
    note["refs"][0]["start_byte"] = json!(2);
    let saved = write(&mut lib, "create", "note", note).unwrap();
    let mut split = json!({"action":"split","id":saved["block_id"],"expected_version":1,"note_version":1,"at_byte":3});
    assert_eq!(
        write(&mut lib, "update", "bad-split", split.clone())
            .unwrap_err()
            .code(),
        "invalid_input"
    );
    split["at_byte"] = json!(2);
    write(&mut lib, "update", "split", split).unwrap();
    let latest = read(&mut lib, &saved["id"], None);
    let tail = &latest["metadata"]["blocks"][1]["id"];
    assert_ne!(tail, &saved["block_id"]);
    assert_eq!(latest["blocks"][0]["id"], saved["block_id"]);
    assert_eq!(latest["blocks"][0]["content"], "é");
    assert_eq!(latest["blocks"][1]["content"], "猫!");
    let tail = read(&mut lib, tail, None);
    assert_eq!(tail["metadata"]["refs"][0]["start_byte"], 0);
    assert_eq!(tail["metadata"]["refs"][0]["end_byte"], 3);
    assert_eq!(
        tail["metadata"]["refs"][0]["pinned_revision"],
        concept["revision_id"]
    );
    let original = read(
        &mut lib,
        &saved["block_id"],
        Some(&saved["block_revision_id"]),
    );
    assert_eq!(original["content"], "é猫!");
    assert_eq!(original["metadata"]["refs"][0]["start_byte"], 2);
}

#[test]
fn block_edit_advances_snapshot_and_only_live_reference_follows() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = Library::init(dir.path()).unwrap();
    let target = write(
        &mut lib,
        "create",
        "target",
        json!({"kind":"note","text":"before"}),
    )
    .unwrap();
    let citing = write(&mut lib, "create", "citing", json!({
        "kind":"note","text":"live pinned","refs":[
            {"start_byte":0,"end_byte":4,"target_id":target["block_id"]},
            {"start_byte":5,"end_byte":11,"target_id":target["block_id"],"pinned_revision":target["block_revision_id"]}
        ]
    })).unwrap();

    let edited = write(&mut lib, "update", "edit", json!({
        "action":"edit","id":target["block_id"],"expected_version":1,"note_version":1,"text":"after"
    })).unwrap();

    let citations = read(&mut lib, &citing["block_id"], None);
    assert_eq!(citations["refs"][0]["revision_id"], edited["revision_id"]);
    assert_eq!(citations["refs"][0]["content"], "after");
    assert_eq!(
        citations["refs"][1]["revision_id"],
        target["block_revision_id"]
    );
    assert_eq!(citations["refs"][1]["content"], "before");

    let current = read(&mut lib, &target["id"], None);
    let old = read(&mut lib, &target["id"], Some(&target["revision_id"]));
    assert_eq!(current["blocks"][0]["content"], "after");
    assert_eq!(old["blocks"][0]["content"], "before");
    let history = lib.operate("history", json!({"id":target["id"]})).unwrap();
    assert_eq!(history["items"][0]["revision_id"], current["revision_id"]);
    assert_eq!(history["items"][1]["revision_id"], old["revision_id"]);
}
