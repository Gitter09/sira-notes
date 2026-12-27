use kernel::{CaptureManifest, Error, Library};
use serde_json::{Value, json};
use std::{sync::Barrier, thread};

fn op(lib: &mut Library, name: &str, input: Value) -> Value {
    lib.operate(name, input)
        .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn read(lib: &mut Library, id: &Value) -> Value {
    op(lib, "read", json!({"id": id}))
}

#[test]
fn retry_with_changed_actor_kind_conflicts_without_creating_an_object() {
    let temp = tempfile::tempdir().unwrap();
    let mut lib = Library::init(temp.path().join("library")).unwrap();
    let original = json!({
        "client_id":"shared", "request_id":"original", "kind":"concept", "title":"Original"
    });
    let saved = op(&mut lib, "create", original.clone());

    let mut changed = original.clone();
    changed["actor_kind"] = json!("integration");
    assert!(matches!(
        lib.operate("create", changed.clone()),
        Err(Error::Conflict(_))
    ));

    changed["request_id"] = json!("other");
    let other = op(&mut lib, "create", changed.clone());
    assert_ne!(other["id"], saved["id"]);
    let first = read(&mut lib, &saved["id"]);
    let next = read(&mut lib, &other["id"]);
    assert_eq!(
        next["sequence"].as_i64().unwrap(),
        first["sequence"].as_i64().unwrap() + 1
    );
    assert_eq!(op(&mut lib, "create", original), saved);
    assert_eq!(op(&mut lib, "create", changed), other);
}

#[test]
fn external_client_id_does_not_alias_an_internal_actor() {
    let temp = tempfile::tempdir().unwrap();
    let mut lib = Library::init(temp.path().join("library")).unwrap();
    let mut request = json!({
        "client_id":"first", "request_id":"same", "kind":"concept", "title":"First"
    });
    let first = op(&mut lib, "create", request.clone());
    let actor = read(&mut lib, &first["id"])["author"].clone();
    assert!(actor.is_string());

    request["client_id"] = actor.clone();
    let second = op(&mut lib, "create", request);
    assert_ne!(second["id"], first["id"]);
    assert_ne!(read(&mut lib, &second["id"])["author"], actor);
}

#[test]
fn only_one_connection_advances_version_four_and_the_winner_can_replay() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("library");
    let mut lib = Library::init(&root).unwrap();
    let note = op(
        &mut lib,
        "create",
        json!({
            "client_id": "setup", "request_id": "note", "kind": "note", "text": "original"
        }),
    );
    let id = &note["id"];
    for version in 1..4 {
        assert_eq!(
            op(
                &mut lib,
                "update",
                json!({
                    "client_id": "setup", "request_id": format!("edit-{version}"),
                    "action": "edit", "id": id, "expected_version": version,
                    "title": format!("version {}", version + 1)
                })
            )["version"],
            version + 1
        );
    }

    let requests = ["first", "second"].map(|client| {
        json!({
            "client_id": client, "request_id": "edit", "action": "edit", "id": id,
            "expected_version": 4, "title": client
        })
    });
    let mut first = Library::open(&root).unwrap();
    let mut second = Library::open(&root).unwrap();
    let ready = Barrier::new(2);
    let results = thread::scope(|scope| {
        let first = scope.spawn(|| {
            ready.wait();
            first.operate("update", requests[0].clone())
        });
        let second = scope.spawn(|| {
            ready.wait();
            second.operate("update", requests[1].clone())
        });
        [first.join().unwrap(), second.join().unwrap()]
    });
    let (winner, saved) = match &results {
        [Ok(saved), Err(Error::Conflict(_))] => (0, saved),
        [Err(Error::Conflict(_)), Ok(saved)] => (1, saved),
        _ => panic!("expected one successful edit and one conflict: {results:?}"),
    };
    assert_eq!(saved["version"], 5);
    assert_eq!(op(&mut lib, "update", requests[winner].clone()), *saved);
    let mut changed = requests[winner].clone();
    changed["title"] = json!("reused key with another payload");
    assert!(matches!(
        lib.operate("update", changed),
        Err(Error::Conflict(_))
    ));
    let current = read(&mut lib, id);
    assert_eq!(current["version"], 5);
    assert_eq!(current["title"], requests[winner]["title"]);
    assert_eq!(current["revision_id"], saved["revision_id"]);
    let history = op(&mut lib, "history", json!({"id": id}));
    assert_eq!(history["items"].as_array().unwrap().len(), 5);
}

#[test]
fn moving_and_editing_a_block_preserves_pinned_citations_and_note_snapshots() {
    let temp = tempfile::tempdir().unwrap();
    let mut lib = Library::init(temp.path().join("library").as_path()).unwrap();
    let from = op(
        &mut lib,
        "create",
        json!({
            "client_id":"test", "request_id":"from", "kind":"note", "text":"café"
        }),
    );
    let to = op(
        &mut lib,
        "create",
        json!({
            "client_id":"test", "request_id":"to", "kind":"note", "text":"destination"
        }),
    );
    let block = &from["block_id"];
    let pinned = &from["block_revision_id"];
    let mut citation = json!({
        "client_id":"test", "request_id":"cite", "kind":"note", "text":"é live pinned",
        "refs":[
            {"start_byte":0, "end_byte":1, "target_id":block},
            {"start_byte":8, "end_byte":14, "target_id":block, "pinned_revision":pinned}
        ]
    });
    assert!(lib.operate("create", citation.clone()).is_err());
    citation["refs"][0]["end_byte"] = json!(2);
    let cite = op(&mut lib, "create", citation);
    let mut movement = json!({
        "client_id":"test", "request_id":"move", "action":"move", "id":block,
        "expected_version":1, "parent_id": to["id"], "position":0,
        "from_version":1, "to_version":2
    });
    assert!(matches!(
        lib.operate("update", movement.clone()),
        Err(Error::Conflict(_))
    ));
    assert_eq!(
        read(&mut lib, &from["id"])["revision_id"],
        from["revision_id"]
    );
    assert_eq!(read(&mut lib, &to["id"])["revision_id"], to["revision_id"]);
    movement["to_version"] = json!(1);
    let moved = op(&mut lib, "update", movement);
    let old_parent = read(&mut lib, &from["id"]);
    let new_parent = read(&mut lib, &to["id"]);
    assert_eq!(old_parent["version"], 2);
    assert_eq!(new_parent["version"], 2);
    assert_eq!(old_parent["blocks"], json!([]));
    assert_eq!(new_parent["blocks"][0]["id"], *block);
    assert_eq!(new_parent["blocks"][1]["id"], to["block_id"]);

    let edited = op(
        &mut lib,
        "update",
        json!({
            "client_id":"test", "request_id":"edit", "action":"edit", "id":block,
            "expected_version":moved["version"], "note_version":2, "text":"tea 🫖"
        }),
    );
    let new_parent = read(&mut lib, &to["id"]);
    assert_eq!(new_parent["version"], 3);
    assert_eq!(new_parent["blocks"][0]["content"], "tea 🫖");
    assert_eq!(
        read(&mut lib, &from["id"])["revision_id"],
        old_parent["revision_id"]
    );
    let historical = op(
        &mut lib,
        "read",
        json!({"id":from["id"], "revision_id":from["revision_id"]}),
    );
    assert_eq!(historical["blocks"][0]["id"], *block);
    assert_eq!(historical["blocks"][0]["revision_id"], *pinned);
    assert_eq!(historical["blocks"][0]["content"], "café");

    let citing = read(&mut lib, &cite["block_id"]);
    assert_eq!(citing["refs"][0]["revision_id"], edited["revision_id"]);
    assert_eq!(citing["refs"][0]["content"], "tea 🫖");
    assert_eq!(citing["refs"][1]["revision_id"], *pinned);
    assert_eq!(citing["refs"][1]["content"], "café");
}

#[test]
fn rejected_correction_preserves_the_accepted_edge_and_its_evidence() {
    let temp = tempfile::tempdir().unwrap();
    let mut lib = Library::init(temp.path().join("library").as_path()).unwrap();
    let a = op(
        &mut lib,
        "create",
        json!({
            "client_id":"test", "request_id":"a", "kind":"note", "text":"A claim"
        }),
    );
    let b = op(
        &mut lib,
        "create",
        json!({
            "client_id":"test", "request_id":"b", "kind":"note", "text":"B claim"
        }),
    );
    let edge = op(
        &mut lib,
        "relate",
        json!({
            "client_id":"model", "request_id":"propose", "actor_kind":"model",
            "subject":a["id"], "predicate":"supports", "target":b["id"], "review_state":"proposed",
            "evidence":[{"revision_id":a["block_revision_id"], "stance":"supports"}]
        }),
    );
    let query = json!({"id":a["id"], "basis":"authored"});
    assert_eq!(
        op(&mut lib, "connections", query.clone())["items"],
        json!([])
    );
    let mut proposed = query.clone();
    proposed["include_proposed"] = json!(true);
    assert_eq!(
        op(&mut lib, "connections", proposed)["items"][0]["id"],
        edge["id"]
    );
    let accepted = op(
        &mut lib,
        "update",
        json!({
            "client_id":"test", "request_id":"accept", "action":"accept", "id":edge["id"],
            "expected_version":edge["version"]
        }),
    );
    let before = op(&mut lib, "connections", query.clone());
    assert_eq!(before["items"][0]["id"], edge["id"]);
    assert_eq!(before["items"][0]["review_state"], "accepted");
    assert_eq!(
        before["items"][0]["evidence"][0]["revision_id"],
        a["block_revision_id"]
    );
    let history_query = json!({"id":edge["id"]});
    let history = op(&mut lib, "history", history_query.clone());
    let mut correction = json!({
        "client_id":"test", "request_id":"correct", "action":"correct", "id":edge["id"],
        "expected_version":accepted["version"],
        "replacement":{"subject":a["id"], "predicate":"contradicts", "target":a["id"]}
    });
    assert!(lib.operate("update", correction.clone()).is_err());
    assert_eq!(op(&mut lib, "connections", query.clone()), before);
    assert_eq!(op(&mut lib, "history", history_query), history);
    correction["replacement"]["target"] = b["id"].clone();
    op(&mut lib, "update", correction);
    let after = op(&mut lib, "connections", query);
    let items = after["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_ne!(items[0]["id"], edge["id"]);
    assert_eq!(items[0]["predicate"], "contradicts");
}

#[test]
fn direct_part_of_cycle_is_rejected_without_adding_an_edge() {
    let temp = tempfile::tempdir().unwrap();
    let mut lib = Library::init(temp.path().join("library")).unwrap();
    let a = op(
        &mut lib,
        "create",
        json!({
            "client_id":"test", "request_id":"a", "kind":"concept", "title":"Resolver"
        }),
    );
    let b = op(
        &mut lib,
        "create",
        json!({
            "client_id":"test", "request_id":"b", "kind":"concept", "title":"Cache"
        }),
    );
    op(
        &mut lib,
        "relate",
        json!({
            "client_id":"test", "request_id":"parent", "subject":a["id"], "target":b["id"],
            "predicate":"part_of"
        }),
    );
    assert!(
        lib.operate(
            "relate",
            json!({
                "client_id":"test", "request_id":"cycle", "subject":b["id"], "target":a["id"],
                "predicate":"part_of"
            })
        )
        .is_err()
    );
    let hierarchy = op(
        &mut lib,
        "connections",
        json!({"id":a["id"], "predicate":"part_of"}),
    );
    assert_eq!(hierarchy["items"].as_array().unwrap().len(), 1);
    assert_eq!(hierarchy["items"][0]["subject"], a["id"]);
}

#[test]
fn promotion_binds_multiple_unicode_excerpts_without_rewriting_capture() {
    let temp = tempfile::tempdir().unwrap();
    let mut lib = Library::init(temp.path().join("library")).unwrap();
    let original =
        CaptureManifest::parse(include_str!("../../../fixtures/capture-v1.json")).unwrap();
    let saved = lib.save_capture(&original, &[], "original").unwrap();
    let before = lib.list_inbox().unwrap();
    let mut promotion = json!({
        "client_id":"test", "request_id":"promote", "kind":"promote", "capture_id":original.id,
        "media_kind":"text", "text":"aé 🧭",
        "selectors":[
            {"v":1,"kind":"text","start_byte":1,"end_byte":3,"quote":"é"},
            {"v":1,"kind":"text","start_byte":3,"end_byte":7,"quote":"🧭"}
        ]
    });
    assert!(lib.operate("capture", promotion.clone()).is_err());
    assert_eq!(
        lib.list_inbox().unwrap()[0].digest().unwrap(),
        before[0].digest().unwrap()
    );
    promotion["selectors"][1]["start_byte"] = json!(4);
    promotion["selectors"][1]["end_byte"] = json!(8);
    let promoted = op(&mut lib, "capture", promotion.clone());
    let ids = promoted["excerpt_ids"].as_array().unwrap();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    for (index, id) in ids.iter().enumerate() {
        let excerpt = read(&mut lib, id);
        assert_eq!(excerpt["target_revision"], promoted["source_revision"]);
        assert_eq!(
            excerpt["selector"]["quote"],
            promotion["selectors"][index]["quote"]
        );
        assert_eq!(excerpt["verified"], true);
    }
    let replayed = lib.save_capture(&original, &[], "original").unwrap();
    assert_eq!((replayed.id, replayed.version), (saved.id, saved.version));
}

#[test]
fn source_locators_reject_invalid_time_pages_and_image_regions() {
    let temp = tempfile::tempdir().unwrap();
    let mut lib = Library::init(temp.path().join("library")).unwrap();
    for (media, valid, invalid) in [
        (
            "video",
            json!({"v":1,"kind":"time","start_ms":1122000}),
            json!({"v":1,"kind":"time","start_ms":1122000,"end_ms":1000}),
        ),
        (
            "pdf",
            json!({"v":1,"kind":"pdf","page":1}),
            json!({"v":1,"kind":"pdf","page":0}),
        ),
        (
            "image",
            json!({"v":1,"kind":"image","x":0.5,"y":0,"width":0.5,"height":1}),
            json!({"v":1,"kind":"image","x":0.5,"y":0,"width":0.75,"height":1}),
        ),
    ] {
        let mut request = json!({
            "client_id":"test", "request_id":media, "kind":"source", "media_kind":media,
            "url":format!("https://example.org/{media}"), "selector":invalid
        });
        assert!(lib.operate("capture", request.clone()).is_err(), "{media}");
        request["selector"] = valid;
        let saved = op(&mut lib, "capture", request.clone());
        assert_eq!(op(&mut lib, "capture", request.clone()), saved);
        let excerpt = read(&mut lib, &saved["excerpt_id"]);
        assert_eq!(excerpt["selector"], request["selector"]);

        if media == "video" {
            request["request_id"] = json!("later-clip");
            request["selector"]["start_ms"] = json!(1200000);
            let later = op(&mut lib, "capture", request);
            assert_eq!(later["source_id"], saved["source_id"]);
            assert_ne!(later["excerpt_id"], saved["excerpt_id"]);
        }
    }
}
