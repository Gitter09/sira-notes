use kernel::{CaptureManifest, Error, Library};
use serde_json::{Value, json};

fn write(library: &mut Library, op: &str, request: &str, mut input: Value) -> Value {
    input["client_id"] = json!("queries-test");
    input["request_id"] = json!(request);
    library.operate(op, input).unwrap()
}

#[test]
fn legacy_capture_sharing_a_seed_predicate_id_remains_a_capture() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path().join("library")).unwrap();
    let manifest =
        CaptureManifest::parse(include_str!("../../../fixtures/capture-v1.json")).unwrap();
    library
        .save_capture(&manifest, &[], "seed collision")
        .unwrap();

    let read = library.operate("read", json!({"id":manifest.id})).unwrap();
    assert_eq!(read["kind"], "capture");
    let search = library
        .operate("search", json!({"text":"old address","kind":"capture"}))
        .unwrap();
    assert_eq!(search["items"][0]["id"], manifest.id);

    write(
        &mut library,
        "create",
        "capture-predicate",
        json!({"kind":"predicate","key":"records","label":"records","inverse_label":"recorded by",
            "subject_kind":"capture","target_kind":"concept"}),
    );
    let concept = write(
        &mut library,
        "create",
        "capture-topic",
        json!({"kind":"concept","title":"DNS caching"}),
    );
    let relation = write(
        &mut library,
        "relate",
        "capture-relation",
        json!({"subject":manifest.id,"predicate":"records","target":concept["id"]}),
    );
    let paths = library
        .operate("connections", json!({"id":manifest.id,"basis":"authored"}))
        .unwrap();
    assert_eq!(paths["items"][0]["id"], relation["id"]);

    let note = write(
        &mut library,
        "create",
        "capture-reference",
        json!({"kind":"note","text":"DNS","refs":[{"start_byte":0,"end_byte":3,"target_id":manifest.id}]}),
    );
    let block = library
        .operate("read", json!({"id":note["block_id"]}))
        .unwrap();
    assert_eq!(block["refs"][0]["available"], true);
}

#[test]
fn generic_document_writes_cannot_mutate_internal_subtypes_or_reference_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path().join("library")).unwrap();
    let subject = write(
        &mut library,
        "create",
        "subject",
        json!({"kind":"concept","title":"Subject"}),
    );
    let target = write(
        &mut library,
        "create",
        "target",
        json!({"kind":"concept","title":"Target"}),
    );
    let predicate = write(
        &mut library,
        "create",
        "predicate",
        json!({"kind":"predicate","key":"backs","label":"backs","inverse_label":"backed by",
            "subject_kind":"concept","target_kind":"concept"}),
    );
    let proposal = write(
        &mut library,
        "relate",
        "proposal",
        json!({"actor_kind":"integration","review_state":"proposed",
            "subject":subject["id"],"predicate":"backs","target":target["id"]}),
    );

    for (kind, object) in [("predicate", predicate), ("relation", proposal)] {
        let edit = library.operate("update", json!({
            "client_id":"queries-test","request_id":format!("edit-{kind}"),"actor_kind":"integration",
            "action":"edit","id":object["id"],"expected_version":object["version"],"title":"Unauthorized"
        }));
        assert!(matches!(edit, Err(Error::Invalid(_))), "{edit:?}");
        let reference = library.operate(
            "create",
            json!({
                "client_id":"queries-test","request_id":format!("reference-{kind}"),
                "kind":"note","text":"x","refs":[{"start_byte":0,"end_byte":1,
                    "target_id":object["id"],"pinned_revision":object["revision_id"]}]
            }),
        );
        assert!(matches!(reference, Err(Error::Invalid(_))), "{reference:?}");
        let edge = library.operate(
            "relate",
            json!({
                "client_id":"queries-test","request_id":format!("endpoint-{kind}"),
                "subject":object["id"],"predicate":"backs","target":target["id"]
            }),
        );
        assert!(matches!(edge, Err(Error::Invalid(_))), "{edge:?}");
        let read = library.operate("read", json!({"id":object["id"]})).unwrap();
        assert_eq!(read["kind"], kind);
        assert_eq!(read["revision_id"], object["revision_id"]);
    }

    let paths = library
        .operate(
            "connections",
            json!({"id":subject["id"],"basis":"authored"}),
        )
        .unwrap();
    assert_eq!(paths["items"], json!([]));
    let proposed = library
        .operate(
            "connections",
            json!({
                "id":subject["id"],"basis":"authored","include_proposed":true
            }),
        )
        .unwrap();
    assert_eq!(proposed["items"][0]["review_state"], "proposed");
}

#[test]
fn literal_recall_explains_the_directed_path_to_a_saved_exchange() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path().join("library")).unwrap();
    let excerpt = write(
        &mut library,
        "capture",
        "video",
        json!({
            "kind":"source", "url":"https://example.org/dns", "media_kind":"video",
            "selector":{"v":1,"kind":"time","start_ms":1122000},
            "comment":"Why is the old address still cached?"
        }),
    );
    let conversation = write(
        &mut library,
        "capture",
        "conversation",
        json!({
            "kind":"conversation", "host":"omp", "profile":"local", "session_id":"fork",
            "messages":[{"entry_id":"a","role":"assistant","text":"Check the TTL.","parent_key":"omitted","gap":true}]
        }),
    );
    let message = &conversation["message_ids"][0];
    let edge = write(
        &mut library,
        "relate",
        "explains",
        json!({
            "subject":message,"predicate":"explains","target":excerpt["id"],
            "evidence":[{"revision_id":excerpt["revision_id"],"stance":"contextualizes"}]
        }),
    );
    let query = |library: &mut Library, op, input| library.operate(op, input).unwrap();
    let hits = query(&mut library, "search", json!({"text":"old address"}));
    let hit = &hits["items"][0];
    assert_eq!(hit["id"], excerpt["id"]);
    assert_eq!(hit["selector"]["start_ms"], 1122000);
    assert_eq!(hit["url"], "https://example.org/dns");
    let incoming = query(
        &mut library,
        "connections",
        json!({
            "id":hit["id"], "direction":"in", "basis":"authored", "limit":1
        }),
    );
    let backlink = &incoming["items"][0];
    assert_eq!(backlink["id"], edge["id"]);
    assert_eq!(backlink["subject"], *message);
    assert_eq!(backlink["target"], hit["id"]);
    assert_eq!(backlink["inverse"], true);
    assert_eq!(backlink["evidence"][0]["stance"], "contextualizes");
    let all = query(&mut library, "search", json!({"text":"old OR TTL*"}));
    assert_eq!(all["items"], json!([]));
    assert!(
        library
            .operate("search", json!({"text":"old", "raw_sql":"SELECT 1"}))
            .is_err()
    );
}

#[test]
fn scoped_resolution_and_historical_read_keep_branches_distinct() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path().join("library")).unwrap();
    let root = json!({"entry_id":"root","role":"user","text":"Why DNS?","gap":false});
    let left = write(
        &mut library,
        "capture",
        "left",
        json!({
            "kind":"conversation","host":"omp","profile":"p","session_id":"s",
            "messages":[root,{"entry_id":"left","parent_key":"root","role":"assistant","text":"Left","gap":false}]
        }),
    );
    let right = write(
        &mut library,
        "capture",
        "right",
        json!({
            "kind":"conversation","host":"omp","profile":"p","session_id":"s",
            "messages":[root,{"entry_id":"right","parent_key":"root","role":"assistant","text":"Right","gap":false}]
        }),
    );
    assert_eq!(left["message_ids"][0], right["message_ids"][0]);
    let scoped = library
        .operate(
            "resolve",
            json!({
                "adapter":"omp","origin_namespace":"[\"p\",\"s\"]","external_id":"right"
            }),
        )
        .unwrap();
    assert_eq!(scoped["items"][0]["id"], right["message_ids"][1]);
    let old = library
        .operate(
            "read",
            json!({"id":left["id"],"revision_id":left["revision_id"]}),
        )
        .unwrap();
    assert_eq!(old["messages"].as_array().unwrap().len(), 2);
    assert_eq!(old["messages"][1]["entry_id"], "left");
    let current = library
        .operate("read", json!({"id":left["id"],"offset":2,"limit":1}))
        .unwrap();
    assert_eq!(current["messages"][0]["id"], right["message_ids"][1]);
    assert_eq!(
        current["messages"][0]["ancestor_id"],
        left["message_ids"][0]
    );
    let inbox = library.operate("search", json!({"inbox":true})).unwrap();
    assert_eq!(inbox["items"][0]["id"], left["id"]);
}

#[test]
fn deduplicated_video_excerpts_keep_their_own_urls() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path().join("library")).unwrap();
    let mut capture = |seconds: u32| {
        write(
            &mut library,
            "capture",
            &format!("video-{seconds}"),
            json!({
                "kind":"source","media_kind":"video",
                "url":format!("https://youtu.be/example?t={seconds}"),
                "selector":{"v":1,"kind":"time","start_ms":seconds * 1000},
                "comment":format!("Timestamp {seconds}")
            }),
        )
    };
    let first = capture(10);
    let second = capture(20);
    assert_eq!(first["source_id"], second["source_id"]);
    let read = library
        .operate(
            "read",
            json!({"id":second["id"],"revision_id":second["revision_id"]}),
        )
        .unwrap();
    let search = library
        .operate("search", json!({"kind":"excerpt","text":"Timestamp 20"}))
        .unwrap();

    assert_eq!(search["items"][0]["id"], second["id"]);
    for item in [&read, &search["items"][0]] {
        assert_eq!(item["url"], "https://youtu.be/example?t=20");
        assert_eq!(item["selector"]["start_ms"], 20_000);
    }
}

#[test]
fn all_promoted_captures_have_distinct_bidirectional_provenance_edges() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path().join("library")).unwrap();
    let mut promote = |suffix: &str| {
        let mut manifest: Value =
            serde_json::from_str(include_str!("../../../fixtures/capture-v1.json")).unwrap();
        let id = format!("01944160-0000-7000-8000-0000000000{suffix}");
        manifest["id"] = json!(id);
        library
            .save_capture(
                &CaptureManifest::parse(&manifest.to_string()).unwrap(),
                &[],
                &format!("provenance-{suffix}"),
            )
            .unwrap();
        let promoted = write(
            &mut library,
            "capture",
            &format!("promote-{suffix}"),
            json!({
                "kind":"promote","capture_id":id,"media_kind":"video",
                "url":"https://youtu.be/example","selectors":[{"v":1,"kind":"time","start_ms":10000}]
            }),
        );
        (id, promoted["source_id"].clone())
    };
    let (first, source) = promote("11");
    let (second, reused) = promote("12");
    assert_eq!(source, reused);

    let outgoing = library
        .operate(
            "connections",
            json!({"id":source,"predicate":"derived_from","direction":"out"}),
        )
        .unwrap();
    let edges = outgoing["items"].as_array().unwrap();
    assert_eq!(edges.len(), 2);
    assert_ne!(edges[0]["id"], edges[1]["id"]);
    for id in [first, second] {
        let edge = edges.iter().find(|edge| edge["target"] == id).unwrap();
        let incoming = library
            .operate(
                "connections",
                json!({"id":id,"predicate":"derived_from","direction":"in"}),
            )
            .unwrap();
        let backlinks = incoming["items"].as_array().unwrap();
        let backlink = backlinks
            .iter()
            .find(|edge| edge["subject"] == source)
            .unwrap();
        assert_eq!(backlink["id"], edge["id"]);
        assert_eq!(backlink["inverse"], true);
    }
}

#[test]
fn later_full_parent_repairs_live_ancestry_but_not_the_old_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path().join("library")).unwrap();
    let answer =
        json!({"entry_id":"a","parent_key":"q","role":"assistant","text":"Check TTL.","gap":true});
    let first = write(
        &mut library,
        "capture",
        "answer-only",
        json!({
            "kind":"conversation","host":"omp","profile":"p","session_id":"late",
            "messages":[answer]
        }),
    );
    write(
        &mut library,
        "capture",
        "partial-question",
        json!({
            "kind":"conversation","host":"omp","profile":"p","session_id":"late",
            "messages":[{"entry_id":"q","role":"user","text":"Why","gap":false,
                "selection_key":"partial","span":{"start_byte":0,"end_byte":3}}]
        }),
    );
    let still_disconnected = library
        .operate("read", json!({"id":first["message_ids"][0]}))
        .unwrap();
    assert!(still_disconnected["ancestor_id"].is_null());
    let question = json!({"entry_id":"q","role":"user","text":"Why stale?","gap":false});
    let mut continuous_answer = answer;
    continuous_answer["gap"] = json!(false);
    let both = write(
        &mut library,
        "capture",
        "question-and-answer",
        json!({
            "kind":"conversation","host":"omp","profile":"p","session_id":"late",
            "messages":[question,continuous_answer]
        }),
    );
    let question_id = &both["message_ids"][0];
    let answer_id = &first["message_ids"][0];
    assert_eq!(*answer_id, both["message_ids"][1]);

    let read = library.operate("read", json!({"id":answer_id})).unwrap();
    assert_eq!(read["ancestor_id"], *question_id);
    assert_eq!(read["gap"], true);
    let old_message = library
        .operate(
            "read",
            json!({"id":answer_id,"revision_id":read["revision_id"]}),
        )
        .unwrap();
    assert!(old_message["ancestor_id"].is_null());
    let live = library.operate("read", json!({"id":first["id"]})).unwrap();
    assert_eq!(live["messages"][0]["id"], *answer_id);
    assert_eq!(live["messages"][0]["ancestor_id"], *question_id);
    let old = library
        .operate(
            "read",
            json!({"id":first["id"],"revision_id":first["revision_id"]}),
        )
        .unwrap();
    assert_eq!(old["messages"].as_array().unwrap().len(), 1);
    assert!(old["messages"][0]["ancestor_id"].is_null());

    for (id, direction) in [(answer_id, "out"), (question_id, "in")] {
        let paths = library
            .operate(
                "connections",
                json!({"id":id,"predicate":"ancestor","direction":direction}),
            )
            .unwrap();
        let edges = paths["items"].as_array().unwrap();
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0]["subject"], *answer_id);
        assert_eq!(edges[0]["target"], *question_id);
    }
}

#[test]
fn late_parent_resolution_cannot_create_ancestry_cycles() {
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path().join("library")).unwrap();
    let mut capture = |entry: &str, parent: &str| {
        write(
            &mut library,
            "capture",
            entry,
            json!({
                "kind":"conversation","host":"omp","profile":"p","session_id":"cycle",
                "messages":[{"entry_id":entry,"parent_key":parent,"role":"user","text":entry,"gap":true}]
            }),
        )
    };
    let first = capture("a", "b");
    capture("b", "a");
    let a = &first["message_ids"][0];
    let read = library.operate("read", json!({"id":a})).unwrap();
    assert!(read["ancestor_id"].is_null());
    let outgoing = library
        .operate(
            "connections",
            json!({"id":a,"predicate":"ancestor","direction":"out"}),
        )
        .unwrap();
    assert_eq!(outgoing["items"], json!([]));
}
