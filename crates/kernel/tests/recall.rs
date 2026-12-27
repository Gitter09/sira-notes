use kernel::Library;
use serde_json::{Value, json};

fn write(library: &mut Library, request: &str, op: &str, mut input: Value) -> Value {
    input["client_id"] = json!("recall-test");
    input["request_id"] = json!(request);
    library.operate(op, input).unwrap()
}

#[test]
fn old_address_recalls_video_approved_exchange_and_latest_note() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path().join("library")).unwrap();
    let excerpt = write(
        &mut library,
        "video",
        "capture",
        json!({
            "kind":"source","url":"https://example.org/dns","media_kind":"video",
            "selector":{"v":1,"kind":"time","start_ms":1122000},
            "comment":"Why is the old address still cached?"
        }),
    );
    let exchange = write(
        &mut library,
        "exchange",
        "capture",
        json!({
            "kind":"conversation","host":"omp","profile":"local","session_id":"dns",
            "messages":[{"entry_id":"q","role":"user","text":"Why is DNS stale?","gap":false},
                {"entry_id":"a","parent_key":"q","role":"assistant","text":"Check the TTL.","gap":false}]
        }),
    );
    let answer = &exchange["message_ids"][1];
    let explains = write(
        &mut library,
        "explain",
        "relate",
        json!({
            "subject":answer,"predicate":"explains","target":excerpt["id"],
            "actor_kind":"model","review_state":"proposed",
            "evidence":[{"revision_id":excerpt["revision_id"],"stance":"contextualizes"}]
        }),
    );
    write(
        &mut library,
        "approve",
        "update",
        json!({
            "action":"accept","id":explains["id"],"expected_version":explains["version"]
        }),
    );
    let note = write(
        &mut library,
        "note",
        "create",
        json!({
            "kind":"note","title":"DNS study notes","text":"TTL matters."
        }),
    );
    let mentions = write(
        &mut library,
        "mentions",
        "relate",
        json!({
            "subject":note["id"],"predicate":"mentions","target":answer
        }),
    );
    let latest = write(
        &mut library,
        "revise-note",
        "update",
        json!({
            "action":"edit","id":note["id"],"expected_version":note["version"],
            "title":"DNS cache expiry"
        }),
    );

    let hits = library
        .operate("search", json!({"text":"old address"}))
        .unwrap();
    let hit = &hits["items"][0];
    assert_eq!(hit["id"], excerpt["id"]);
    assert_eq!(hit["matched_fields"], json!(["body"]));
    assert_eq!(hit["selector"]["start_ms"], 1122000);
    assert_eq!(hit["url"], "https://example.org/dns");
    assert_eq!(hit["available_offline"], false);

    for (target, subject, edge) in [
        (&hit["id"], answer, &explains["id"]),
        (answer, &note["id"], &mentions["id"]),
    ] {
        let incoming = library
            .operate(
                "connections",
                json!({
                    "id":target,"direction":"in","basis":"authored"
                }),
            )
            .unwrap();
        assert!(
            incoming["items"].as_array().unwrap().iter().any(|link| {
                link["id"] == *edge
                    && link["subject"] == *subject
                    && link["target"] == *target
                    && link["review_state"] == "accepted"
            }),
            "{incoming}"
        );
    }
    let path = library
        .operate(
            "connections",
            json!({"id":hit["id"],"direction":"in","depth":2,"basis":"authored"}),
        )
        .unwrap();
    assert_eq!(path["items"][1]["other_id"], note["id"]);
    assert_ne!(
        path["items"][0]["origin_actor"],
        path["items"][0]["reviewer"]
    );
    assert_eq!(path["items"][1]["path"][0]["id"], explains["id"]);
    let message = library
        .operate("search", json!({"text":"Check the TTL","kind":"message"}))
        .unwrap();
    assert_eq!(message["items"][0]["id"], *answer);
    assert_eq!(message["items"][0]["matched_fields"], json!(["body"]));
    let current = library.operate("read", json!({"id":note["id"]})).unwrap();
    assert_eq!(current["version"], latest["version"]);
    assert_eq!(current["title"], "DNS cache expiry");
    let mut mirror =
        kernel::Mirror::open(&dir.path().join("phone"), &library.id().unwrap()).unwrap();
    mirror
        .apply(
            &kernel::MirrorFeed::default()
                .delta(&library, &mirror.inventory().unwrap())
                .unwrap(),
        )
        .unwrap();
    assert_eq!(
        mirror
            .query(kernel::ClientQuery::Search(json!({"text":"old address"})))
            .unwrap()
            .result,
        hits
    );
    assert_eq!(
        mirror
            .query(kernel::ClientQuery::Connections(
                json!({"id":hit["id"],"direction":"in","depth":2,"basis":"authored"})
            ))
            .unwrap()
            .result,
        path
    );
}

#[test]
fn search_order_survives_reindex_and_cursor_rejects_mutations() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path().join("library")).unwrap();
    for (id, title) in [("near", "Old address in DNS"), ("exact", "Old address")] {
        write(
            &mut library,
            id,
            "create",
            json!({"kind":"concept","title":title}),
        );
    }
    let query = json!({"text":"old address","kind":"concept","limit":1});
    let first = library.operate("search", query.clone()).unwrap();
    assert_eq!(first["items"][0]["title"], "Old address");
    assert_eq!(first["items"][0]["matched_fields"], json!(["title"]));
    assert_eq!(first["truncated"], true);
    assert!(first["next_cursor"].is_string());
    let mut next = query.clone();
    next["cursor"] = first["next_cursor"].clone();
    let second = library.operate("search", next.clone()).unwrap();
    assert_eq!(second["items"][0]["title"], "Old address in DNS");
    assert_eq!(second["truncated"], false);
    assert!(second["next_cursor"].is_null());

    library.reindex().unwrap();
    assert_eq!(library.operate("search", query.clone()).unwrap(), first);
    assert_eq!(library.operate("search", next.clone()).unwrap(), second);
    let bundle = dir.path().join("bundle");
    library.export(&bundle, false).unwrap();
    let mut rebuilt = Library::import(&bundle, &dir.path().join("rebuilt")).unwrap();
    assert_eq!(rebuilt.operate("search", query).unwrap(), first);
    assert_eq!(rebuilt.operate("search", next.clone()).unwrap(), second);

    write(
        &mut library,
        "new",
        "create",
        json!({"kind":"concept","title":"New DNS entry"}),
    );
    assert_eq!(
        library.operate("search", next).unwrap_err().code(),
        "stale_cursor"
    );
}
