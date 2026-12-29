use kernel::Library;
use serde_json::{Value, json};
fn change(db: &mut Library, mut input: Value) -> kernel::Result<Value> {
    input["client_id"] = json!("identity");
    input["request_id"] = json!(uuid::Uuid::now_v7().to_string());
    db.operate(
        if input.get("action").is_some() {
            "update"
        } else {
            "create"
        },
        input,
    )
}
#[test]
fn reviewed_identity_survives_export_and_undo_checks_changes() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::init(dir.path().join("db")).unwrap();
    let [a, b] = ["Resolver", "DNS"]
        .map(|title| change(&mut db, json!({"kind":"concept","title":title})).unwrap());
    for obj in [&a, &b] {
        change(
            &mut db,
            json!({"action":"alias","id":obj["id"],"spelling":"lookup"}),
        )
        .unwrap();
    }
    assert_eq!(
        db.operate("resolve", json!({"title":"LOOKUP"})).unwrap()["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let note=change(&mut db,json!({"kind":"note","text":"lookup evidence","title":"Before",
        "refs":[{"start_byte":0,"end_byte":6,"target_id":a["id"],"pinned_revision":a["revision_id"]}]})).unwrap();
    for target in [&a, &b] {
        db.operate("relate",json!({"client_id":"edge","request_id":target["id"],"subject":note["id"],"predicate":"about","target":target["id"],
           "evidence":[{"revision_id":note["revision_id"],"stance":"supports"}]})).unwrap();
    }
    change(
        &mut db,
        json!({"action":"edit","id":note["id"],"title":"After","expected_version":1}),
    )
    .unwrap();
    let pair = json!({"id":a["id"],"survivor_id":b["id"]});
    let review = db.operate("resolve", pair.clone()).unwrap();
    assert_eq!(review["duplicate_edges"].as_array().unwrap().len(), 2);
    let merge = json!({"action":"merge","id":a["id"],"survivor_id":b["id"],"preview_sequence":review["sequence"]});
    let mut model = merge.clone();
    model["actor_kind"] = json!("model");
    assert!(change(&mut db, model).is_err());
    let merged = change(&mut db, merge.clone()).unwrap();
    let export = dir.path().join("export");
    db.export(&export, false).unwrap();
    let mut restored = Library::import(&export, &dir.path().join("restored")).unwrap();
    let refs = restored
        .operate(
            "connections",
            json!({"id":note["block_id"],"basis":"derived"}),
        )
        .unwrap();
    assert_eq!(refs["items"][0]["target"], a["id"]);
    assert_eq!(refs["items"][0]["live_target"], b["id"]);
    let query = json!({"id":a["id"],"basis":"authored","budget":1});
    let graph = restored.operate("connections", query.clone()).unwrap();
    assert_eq!(graph, db.operate("connections", query).unwrap());
    assert_eq!(graph["items"].as_array().unwrap().len(), 1);
    assert_eq!(graph["items"][0]["edge_ids"].as_array().unwrap().len(), 2);
    assert_eq!(
        graph["items"][0]["evidence"][0]["revision_id"],
        note["revision_id"]
    );
    assert_eq!(graph["items"][0]["evidence"][0]["stale"], true);
    assert!(
        change(
            &mut restored,
            json!({"action":"edit","id":a["id"],"title":"Lost","expected_version":1})
        )
        .is_err()
    );
    assert_eq!(
        restored.operate("read", json!({"id":a["id"]})).unwrap()["id"],
        b["id"]
    );
    assert_eq!(
        restored
            .operate("read", json!({"id":a["id"],"revision_id":a["revision_id"]}))
            .unwrap()["id"],
        a["id"]
    );
    assert_eq!(
        restored
            .operate("search", json!({"text":"Resolver"}))
            .unwrap()["items"][0]["id"],
        b["id"]
    );
    let mut mirror =
        kernel::Mirror::open(&dir.path().join("mirror"), &restored.id().unwrap()).unwrap();
    let mut feed = kernel::MirrorFeed::default();
    let mut refresh = |source: &Library| {
        let delta = feed.delta(source, &mirror.checkpoint().unwrap()).unwrap();
        mirror.apply(&delta).unwrap();
        mirror
            .query(kernel::ClientQuery::Search(json!({"text":"Resolver"})))
            .unwrap()
            .result
    };
    assert_eq!(refresh(&restored)["items"][0]["id"], b["id"]);
    let undo = json!({"action":"undo_merge","id":a["id"],"merge_sequence":merged["sequence"]});
    change(&mut restored, undo.clone()).unwrap();
    assert_eq!(refresh(&restored)["items"][0]["id"], a["id"]);
    assert_eq!(
        restored.operate("read", json!({"id":a["id"]})).unwrap()["id"],
        a["id"]
    );
    change(
        &mut db,
        json!({"action":"alias","id":b["id"],"spelling":"another"}),
    )
    .unwrap();
    assert!(change(&mut db, undo).is_err());
    assert!(change(&mut restored, merge).is_err());
}
#[test]
fn merged_type_changes_guard_undo_and_remove_inherited_memberships() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::init(dir.path().join("db")).unwrap();
    let [a, b, x] = ["A", "B", "X"]
        .map(|title| change(&mut db, json!({"kind":"concept","title":title})).unwrap());
    let p = change(
        &mut db,
        json!({"action":"define_property","id":a["id"],"name":"Flag","value_kind":"boolean"}),
    )
    .unwrap();
    change(
        &mut db,
        json!({"action":"set_type","id":x["id"],"type_id":a["id"],"enabled":true}),
    )
    .unwrap();
    let review = db
        .operate("resolve", json!({"id":a["id"],"survivor_id":b["id"]}))
        .unwrap();
    let merge=change(&mut db,json!({"action":"merge","id":a["id"],"survivor_id":b["id"],"preview_sequence":review["sequence"]})).unwrap();
    change(
        &mut db,
        json!({"action":"set_property","id":x["id"],"property_id":p["property_id"],"value":true}),
    )
    .unwrap();
    assert!(
        change(
            &mut db,
            json!({"action":"undo_merge","id":a["id"],"merge_sequence":merge["sequence"]})
        )
        .is_err()
    );
    change(
        &mut db,
        json!({"action":"set_type","id":x["id"],"type_id":b["id"],"enabled":false}),
    )
    .unwrap();
    assert_eq!(
        db.operate("read", json!({"id":x["id"]})).unwrap()["types"],
        json!([])
    );
    let export = dir.path().join("export");
    db.export(&export, false).unwrap();
    let mut restored = Library::import(&export, &dir.path().join("restored")).unwrap();
    assert_eq!(
        restored.operate("read", json!({"id":x["id"]})).unwrap()["properties"]
            [p["property_id"].as_str().unwrap()],
        true
    );
}

#[test]
fn typed_values_survive_membership_removal() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Library::init(dir.path().join("db")).unwrap();
    let t = change(&mut db, json!({"kind":"concept","title":"Reading"})).unwrap();
    let n = change(&mut db, json!({"kind":"note","text":"review"})).unwrap();
    let p = change(
        &mut db,
        json!({"action":"define_property","id":t["id"],"name":"Due","value_kind":"date"}),
    )
    .unwrap();
    change(
        &mut db,
        json!({"action":"set_type","id":n["id"],"type_id":t["id"],"enabled":true}),
    )
    .unwrap();
    let mut set = json!({"action":"set_property","id":n["id"],"property_id":p["property_id"],"value":"2026-02-29"});
    assert!(change(&mut db, set.clone()).is_err());
    set["value"] = json!("2028-02-29");
    change(&mut db, set.clone()).unwrap();
    set["value"] = json!("2029-02-28");
    assert_eq!(change(&mut db, set).unwrap_err().code(), "conflict");
    let filter =
        json!({"type_id":t["id"],"property":{"property_id":p["property_id"],"value":"2028-02-29"}});
    assert_eq!(
        db.operate("search", filter).unwrap()["items"][0]["id"],
        n["id"]
    );
    change(&mut db,json!({"action":"set_membership","id":t["id"],"property_id":p["property_id"],"enabled":false})).unwrap();
    let read = db.operate("read", json!({"id":n["id"]})).unwrap();
    assert_eq!(
        read["properties"][p["property_id"].as_str().unwrap()],
        "2028-02-29"
    );
}
