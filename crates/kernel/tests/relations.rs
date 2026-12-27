use kernel::{Library, Result, parse_input};
use serde_json::{Value, json};

struct Fixture {
    library: Library,
    _dir: tempfile::TempDir,
    next: u64,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::init(dir.path().join("library")).unwrap();
        Self {
            library,
            _dir: dir,
            next: 0,
        }
    }

    fn write(&mut self, op: &str, mut input: Value) -> Result<Value> {
        self.next += 1;
        input["client_id"] = json!("reader");
        input["request_id"] = json!(self.next.to_string());
        self.library.operate(op, input)
    }

    fn concept(&mut self, name: &str) -> Value {
        self.write("create", json!({"kind":"concept","title":name}))
            .unwrap()
    }

    fn read(&mut self, id: &Value) -> Value {
        self.library.operate("read", json!({"id":id})).unwrap()
    }

    fn edges(&mut self, id: &Value, include_proposed: bool) -> Vec<Value> {
        self.library
            .operate(
                "connections",
                json!({"id":id,"include_proposed":include_proposed}),
            )
            .unwrap()["items"]
            .as_array()
            .unwrap()
            .clone()
    }
}

#[test]
fn symmetric_edges_use_canonical_qualifiers_and_preserve_distinct_scope() {
    let mut f = Fixture::new();
    let a = f.concept("a");
    let b = f.concept("b");
    let first = f
        .write(
            "relate",
            json!({"subject":a["id"],"predicate":"related_to","target":b["id"],
        "qualifiers":{"b":{"x":1,"y":2},"a":[2,1]}}),
        )
        .unwrap();
    let reverse = f
        .write(
            "relate",
            json!({"subject":b["id"],"predicate":"related_to","target":a["id"],
        "qualifiers":{"a":[2,1],"b":{"y":2,"x":1}}}),
        )
        .unwrap();
    assert_eq!(first["id"], reverse["id"]);
    assert_eq!(first["version"], reverse["version"]);
    let mut ids = vec![first["id"].clone()];
    for qualifiers in [
        Some(json!({"b":{"x":1,"y":2},"a":[1,2]})),
        Some(Value::Null),
        None,
    ] {
        let mut input = json!({"subject":a["id"],"predicate":"related_to","target":b["id"]});
        if let Some(qualifiers) = qualifiers {
            input["qualifiers"] = qualifiers;
        }
        let edge = f.write("relate", input).unwrap();
        assert!(!ids.contains(&edge["id"]));
        ids.push(edge["id"].clone());
    }
    assert!(parse_input(r#"{"qualifiers":{"nested":{"x":1,"x":2}}}"#).is_err());
}

#[test]
fn temporal_identity_normalizes_offsets_and_rejects_empty_intervals() {
    let mut f = Fixture::new();
    let a = f.concept("a");
    let b = f.concept("b");
    let mut link = json!({"subject":a["id"],"predicate":"about","target":b["id"],
        "valid_from":"2025-01-01T00:00:00.000000001Z","valid_to":"2025-01-01T00:00:00.000000002Z"});
    let first = f.write("relate", link.clone()).unwrap();
    link["valid_from"] = json!("2024-12-31T19:00:00.000000001-05:00");
    assert_eq!(f.write("relate", link.clone()).unwrap()["id"], first["id"]);
    link["valid_from"] = link["valid_to"].clone();
    assert!(f.write("relate", link.clone()).is_err());
    link["valid_to"] = json!("2025-01-01T00:00:00.000000003Z");
    assert_ne!(f.write("relate", link.clone()).unwrap()["id"], first["id"]);
    link["valid_to"] = Value::Null;
    let open = f.write("relate", link.clone()).unwrap();
    link.as_object_mut().unwrap().remove("valid_to");
    assert_eq!(f.write("relate", link).unwrap()["id"], open["id"]);
}

#[test]
fn correction_rejects_cycle_atomically_and_replays_original_result() {
    let mut f = Fixture::new();
    let a = f.concept("a");
    let b = f.concept("b");
    let c = f.concept("c");
    let ab = f
        .write(
            "relate",
            json!({"subject":a["id"],"predicate":"part_of","target":b["id"]}),
        )
        .unwrap();
    f.write(
        "relate",
        json!({"subject":b["id"],"predicate":"part_of","target":c["id"]}),
    )
    .unwrap();
    f.write(
        "relate",
        json!({"subject":a["id"],"predicate":"part_of","target":c["id"]}),
    )
    .unwrap();
    let mut correct = json!({"action":"correct","id":ab["id"],"expected_version":ab["version"],
        "replacement":{"subject":c["id"],"predicate":"part_of","target":a["id"]},
        "client_id":"review","request_id":"correction"});
    assert!(f.library.operate("update", correct.clone()).is_err());
    assert_eq!(f.read(&ab["id"])["version"], ab["version"]);
    assert!(
        f.edges(&a["id"], false)
            .iter()
            .any(|edge| edge["id"] == ab["id"])
    );
    correct["replacement"] = json!({"subject":a["id"],"predicate":"about","target":b["id"]});
    let result = f.library.operate("update", correct.clone()).unwrap();
    assert_eq!(
        f.library.operate("update", correct.clone()).unwrap(),
        result
    );
    assert!(
        !f.edges(&a["id"], false)
            .iter()
            .any(|edge| edge["id"] == ab["id"])
    );
    let retired = f.read(&ab["id"]);
    assert_eq!(retired["metadata"]["replacement_id"], result["id"]);
    let historical = f
        .library
        .operate(
            "read",
            json!({"id":ab["id"],"revision_id":ab["revision_id"]}),
        )
        .unwrap();
    assert!(historical["metadata"]["retired_sequence"].is_null());
    assert_eq!(
        historical["metadata"]["origin_actor"],
        retired["metadata"]["origin_actor"]
    );
    let reused_scope = f
        .write(
            "relate",
            json!({"subject":a["id"],"predicate":"part_of","target":b["id"]}),
        )
        .unwrap();
    assert_ne!(reused_scope["id"], ab["id"]);
    correct["replacement"]["predicate"] = json!("mentions");
    assert_eq!(
        f.library.operate("update", correct).unwrap_err().code(),
        "conflict"
    );
}

#[test]
fn proposal_requires_explicit_saving_and_human_review_preserves_origin() {
    let mut f = Fixture::new();
    let a = f.concept("a");
    let b = f.concept("b");
    let mut link =
        json!({"subject":a["id"],"predicate":"supports","target":b["id"],"actor_kind":"model"});
    assert!(f.write("relate", link.clone()).is_err());
    link["review_state"] = json!("accepted");
    assert!(f.write("relate", link.clone()).is_err());
    link["review_state"] = json!("proposed");
    let edge = f.write("relate", link.clone()).unwrap();
    let old = f.read(&edge["id"]);
    assert!(f.edges(&a["id"], false).is_empty());
    assert_eq!(f.edges(&a["id"], true)[0]["review_state"], "proposed");
    let repeated_by_human = f
        .write(
            "relate",
            json!({"subject":a["id"],"predicate":"supports","target":b["id"]}),
        )
        .unwrap();
    assert_eq!(repeated_by_human["review_state"], "proposed");
    assert_eq!(repeated_by_human["version"], edge["version"]);
    let mut accept = json!({"action":"accept","id":edge["id"],"expected_version":edge["version"],"actor_kind":"integration"});
    assert!(f.write("update", accept.clone()).is_err());
    accept["actor_kind"] = json!("human");
    f.write("update", accept.clone()).unwrap();
    assert_eq!(f.write("update", accept).unwrap_err().code(), "conflict");
    assert_eq!(f.edges(&a["id"], false)[0]["review_state"], "accepted");
    let current = f.read(&edge["id"]);
    assert!(old["metadata"]["origin_actor"].is_string());
    assert_eq!(
        old["metadata"]["origin_actor"],
        current["metadata"]["origin_actor"]
    );
    assert_ne!(
        current["metadata"]["reviewer"],
        current["metadata"]["origin_actor"]
    );
}

#[test]
fn typed_predicate_enforces_direction_and_evidence_is_idempotent() {
    let mut f = Fixture::new();
    let concept = f.concept("a");
    let note = f
        .write("create", json!({"kind":"note","text":"evidence"}))
        .unwrap();
    let definition = json!({"kind":"predicate","key":"documented_in","label":"documented in",
        "inverse_label":"documents","subject_kind":"concept","target_kind":"note"});
    f.write("create", definition.clone()).unwrap();
    assert_eq!(
        f.write("create", definition).unwrap_err().code(),
        "conflict"
    );
    assert!(
        f.write(
            "relate",
            json!({"subject":note["id"],"predicate":"documented_in","target":concept["id"]})
        )
        .is_err()
    );
    let mut link = json!({"subject":concept["id"],"predicate":"documented_in","target":note["id"]});
    let bare = f.write("relate", link.clone()).unwrap();
    link["evidence"] = json!([{ "revision_id":note["revision_id"], "stance":"supports" },
                              { "revision_id":note["revision_id"], "stance":"challenges" }]);
    let supported = f.write("relate", link.clone()).unwrap();
    assert_eq!(bare["id"], supported["id"]);
    assert_ne!(bare["version"], supported["version"]);
    assert_eq!(
        f.write("relate", link).unwrap()["revision_id"],
        supported["revision_id"]
    );
    assert_eq!(
        f.edges(&concept["id"], false)[0]["evidence"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn internal_objects_cannot_be_relation_endpoints_or_evidence() {
    let mut f = Fixture::new();
    let a = f.concept("a");
    let b = f.concept("b");
    let predicate = f
        .write(
            "create",
            json!({"kind":"predicate","key":"refines","label":"refines","inverse_label":"refined by"}),
        )
        .unwrap();
    let mut link = json!({"subject":a["id"],"predicate":"about","target":b["id"]});
    let relation = f.write("relate", link.clone()).unwrap();
    link["predicate"] = json!("refines");
    for object in [predicate, relation] {
        for position in ["subject", "target"] {
            let mut invalid = link.clone();
            invalid[position] = object["id"].clone();
            let err = f.write("relate", invalid).unwrap_err();
            assert!(
                err.to_string()
                    .contains("internal objects cannot be relation endpoints")
            );
        }
        let mut invalid = link.clone();
        invalid["evidence"] = json!([{"revision_id":object["revision_id"],"stance":"supports"}]);
        let err = f.write("relate", invalid).unwrap_err();
        assert!(
            err.to_string()
                .contains("internal objects cannot be relation evidence")
        );
    }
    assert_eq!(f.edges(&a["id"], true).len(), 1);
}

#[test]
fn model_cannot_add_evidence_to_an_accepted_relation() {
    let mut f = Fixture::new();
    let a = f.concept("a");
    let b = f.concept("b");
    let mut link = json!({"subject":a["id"],"predicate":"about","target":b["id"],
        "evidence":[{"revision_id":a["revision_id"],"stance":"supports"}]});
    let accepted = f.write("relate", link.clone()).unwrap();
    link["actor_kind"] = json!("model");
    link["review_state"] = json!("proposed");
    assert_eq!(f.write("relate", link.clone()).unwrap(), accepted);
    link["evidence"][0]["revision_id"] = b["revision_id"].clone();
    assert_eq!(f.write("relate", link).unwrap_err().code(), "conflict");
    let current = f.read(&accepted["id"]);
    assert_eq!(current["version"], accepted["version"]);
    assert_eq!(
        current["metadata"]["evidence"],
        json!([{"revision_id":a["revision_id"],"stance":"supports","excerpt_id":null}])
    );
}

#[test]
fn repeated_selected_conversation_links_share_one_initial_revision() {
    let mut f = Fixture::new();
    let target = f.concept("target");
    let link = json!({"index":0,"target":target["id"],"predicate":"about"});
    f.write("capture", json!({"kind":"conversation","actor_kind":"integration","host":"omp",
        "profile":"synthetic","session_id":"s","messages":[{"entry_id":"1","role":"user","text":"Question","gap":false}],
        "links":[link,link]})).unwrap();
    let edges = f.edges(&target["id"], true);
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0]["review_state"], "proposed");
    assert_eq!(f.read(&edges[0]["id"])["version"], 1);
}

#[test]
fn evidence_anchor_must_belong_to_the_pinned_revision() {
    let mut f = Fixture::new();
    let a = f.concept("a");
    let b = f.concept("b");
    let source = f
        .write(
            "create",
            json!({"kind":"source","text":"quoted",
        "selector":{"v":1,"kind":"text","start_byte":0,"end_byte":6,"quote":"quoted"}}),
        )
        .unwrap();
    let mut link = json!({"subject":a["id"],"predicate":"supports","target":b["id"],"evidence":[
        {"revision_id":b["revision_id"],"excerpt_id":source["excerpt_id"],"stance":"supports"}]});
    assert!(f.write("relate", link.clone()).is_err());
    assert!(f.edges(&a["id"], false).is_empty());
    link["evidence"][0]["revision_id"] = source["source_revision"].clone();
    f.write("relate", link).unwrap();
    assert_eq!(
        f.edges(&a["id"], false)[0]["evidence"][0]["excerpt_id"],
        source["excerpt_id"]
    );
}
