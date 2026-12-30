use kernel::{Error, Library};
use serde_json::{Value, json};

fn write(
    library: &mut Library,
    request: &str,
    op: &str,
    mut input: Value,
) -> kernel::Result<Value> {
    input["client_id"] = json!("board-test");
    input["request_id"] = json!(request);
    library.operate(op, input)
}

fn board_op(
    library: &mut Library,
    request: &str,
    board: &Value,
    mut op: Value,
) -> kernel::Result<Value> {
    op["action"] = json!("board");
    op["id"] = board["id"].clone();
    op["expected_version"] = board["version"].clone();
    write(library, request, "update", op)
}

fn read(library: &mut Library, id: &Value) -> Value {
    library.operate("read", json!({"id":id})).unwrap()
}

#[test]
fn collections_share_objects_without_owning_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = Library::init(dir.path().join("library")).unwrap();
    let note = write(
        &mut lib,
        "note",
        "create",
        json!({"kind":"note","title":"DNS","text":"old address"}),
    )
    .unwrap();
    for name in ["Networks", "Review"] {
        let c = write(
            &mut lib,
            name,
            "create",
            json!({"kind":"collection","title":name}),
        )
        .unwrap();
        write(&mut lib,&format!("add-{name}"),"update",json!({"action":"collection","id":c["id"],"expected_version":1,"op":"membership","object_id":note["id"],"enabled":true})).unwrap();
        assert_eq!(
            read(&mut lib, &c["id"])["metadata"]["members"],
            json!([note["id"]])
        );
        if name == "Review" {
            write(&mut lib,"rename","update",json!({"action":"collection","id":c["id"],"expected_version":2,"op":"rename","title":"Later"})).unwrap();
            write(&mut lib,"remove","update",json!({"action":"collection","id":c["id"],"expected_version":3,"op":"membership","object_id":note["id"],"enabled":false})).unwrap();
            assert_eq!(read(&mut lib, &c["id"])["metadata"]["members"], json!([]));
            write(
                &mut lib,
                "trash",
                "update",
                json!({"action":"trash","id":c["id"],"expected_version":4}),
            )
            .unwrap();
        }
    }
    assert_eq!(read(&mut lib, &note["id"])["title"], "DNS");
}

#[test]
fn placements_share_one_note_and_undo_preserves_citations() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path().join("library")).unwrap();
    let note = write(
        &mut library,
        "note",
        "create",
        json!({"kind":"note","title":"Original","text":"Details."}),
    )
    .unwrap();
    let target = write(
        &mut library,
        "target",
        "create",
        json!({"kind":"concept","title":"Target"}),
    )
    .unwrap();
    let citation = write(
        &mut library,
        "cite",
        "relate",
        json!({
            "subject":note["id"],"target":target["id"],"predicate":"explains",
            "evidence":[{"revision_id":note["revision_id"],"stance":"supports"}]
        }),
    )
    .unwrap();
    let board = write(
        &mut library,
        "board",
        "create",
        json!({"kind":"board","title":"Study"}),
    )
    .unwrap();
    let first = board_op(
        &mut library,
        "first",
        &board,
        json!({"op":"place","object_id":note["id"],"x":0,"y":0}),
    )
    .unwrap();
    let second = board_op(
        &mut library,
        "second",
        &first,
        json!({"op":"place","object_id":note["id"],"x":20,"y":30}),
    )
    .unwrap();
    assert_ne!(first["placement_id"], second["placement_id"]);
    let edited = write(
        &mut library,
        "edit",
        "update",
        json!({"action":"edit","id":note["id"],"expected_version":1,"title":"Edited"}),
    )
    .unwrap();
    let moved = board_op(
        &mut library,
        "move",
        &second,
        json!({"op":"move","placement_id":first["placement_id"],"x":40,"y":50}),
    )
    .unwrap();
    let snapshot = read(&mut library, &board["id"]);
    let placements = snapshot["placements"].as_array().unwrap();
    assert_eq!(placements.len(), 2);
    assert_eq!(placements[0]["x"].as_f64(), Some(40.0));
    assert_eq!(placements[1]["x"].as_f64(), Some(20.0));
    for placement in placements {
        assert_eq!(placement["title"], "Edited");
        assert_eq!(placement["revision_id"], edited["revision_id"]);
    }
    let removal = board_op(
        &mut library,
        "remove",
        &moved,
        json!({"op":"remove","placement_id":first["placement_id"]}),
    )
    .unwrap();
    assert_eq!(
        read(&mut library, &board["id"])["placements"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(matches!(
        board_op(&mut library, "stale", &moved, json!({"op":"undo"})),
        Err(Error::Conflict(_))
    ));
    board_op(&mut library, "undo", &removal, json!({"op":"undo"})).unwrap();
    assert_eq!(
        read(&mut library, &board["id"])["placements"],
        snapshot["placements"]
    );
    assert_eq!(
        read(&mut library, &citation["id"])["metadata"]["evidence"][0]["revision_id"],
        note["revision_id"]
    );
    write(
        &mut library,
        "trash",
        "update",
        json!({"action":"trash","id":note["id"],"expected_version":edited["version"]}),
    )
    .unwrap();
    for placement in read(&mut library, &board["id"])["placements"]
        .as_array()
        .unwrap()
    {
        assert_eq!(placement["available"], false);
        assert!(placement["title"].is_null());
    }
}

#[test]
fn visual_lines_need_human_confirmation_and_survive_interchange() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path().join("library")).unwrap();
    let a = write(
        &mut library,
        "a",
        "create",
        json!({"kind":"concept","title":"A"}),
    )
    .unwrap();
    let b = write(
        &mut library,
        "b",
        "create",
        json!({"kind":"concept","title":"B"}),
    )
    .unwrap();
    let board = write(
        &mut library,
        "board",
        "create",
        json!({"kind":"board","title":"Diagram"}),
    )
    .unwrap();
    assert!(
        board_op(
            &mut library,
            "invalid",
            &board,
            json!({"op":"place","object_id":a["id"],"x":null,"y":0})
        )
        .is_err()
    );
    let a_placed = board_op(
        &mut library,
        "pa",
        &board,
        json!({"op":"place","object_id":a["id"],"x":0,"y":0}),
    )
    .unwrap();
    let b_placed = board_op(
        &mut library,
        "pb",
        &a_placed,
        json!({"op":"place","object_id":b["id"],"x":1,"y":1}),
    )
    .unwrap();
    let line = board_op(
        &mut library,
        "line",
        &b_placed,
        json!({"op":"line","from":a_placed["placement_id"],"to":b_placed["placement_id"]}),
    )
    .unwrap();
    let connections = |library: &mut Library| {
        library
            .operate("connections", json!({"id":a["id"]}))
            .unwrap()
    };
    assert!(
        connections(&mut library)["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let mut promote =
        json!({"op":"promote","line_id":line["line_id"],"predicate":"explains","confirmed":false});
    assert!(board_op(&mut library, "unconfirmed", &line, promote.clone()).is_err());
    promote["confirmed"] = json!(true);
    promote["actor_kind"] = json!("model");
    assert!(board_op(&mut library, "model", &line, promote.clone()).is_err());
    promote.as_object_mut().unwrap().remove("actor_kind");
    let relation = board_op(&mut library, "confirmed", &line, promote).unwrap();
    assert_eq!(
        read(&mut library, &relation["id"])["metadata"]["target"],
        b["id"]
    );
    let snapshot = read(&mut library, &board["id"]);
    assert_eq!(snapshot["lines"][0]["id"], line["line_id"]);
    let mut mirror =
        kernel::Mirror::open(&dir.path().join("mirror"), &library.id().unwrap()).unwrap();
    let mut feed = kernel::MirrorFeed::default();
    mirror
        .apply(&feed.delta(&library, &mirror.checkpoint().unwrap()).unwrap())
        .unwrap();
    assert_eq!(
        mirror
            .query(kernel::ClientQuery::Read(json!({"id":board["id"]})))
            .unwrap()
            .result,
        snapshot
    );
    let image = dir.path().join("export");
    library.export(&image, false).unwrap();
    let mut imported = Library::import(&image, &dir.path().join("imported")).unwrap();
    assert_eq!(read(&mut imported, &board["id"]), snapshot);
    assert_eq!(
        read(&mut imported, &relation["id"])["metadata"]["subject"],
        a["id"]
    );
}
