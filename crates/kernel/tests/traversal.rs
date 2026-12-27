use kernel::Library;
use serde_json::{Value, json};

fn write(lib: &mut Library, op: &str, request: &str, mut args: Value) -> Value {
    args["client_id"] = json!("traversal-test");
    args["request_id"] = json!(request);
    lib.operate(op, args).unwrap()
}

#[test]
fn breadth_first_paths_preserve_parallel_edges_and_close_cycles() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = Library::init(dir.path().join("library")).unwrap();
    let [a, b, c] = ["a", "b", "c"].map(|name| {
        write(
            &mut lib,
            "create",
            name,
            json!({"kind":"concept","title":name}),
        )
    });
    write(
        &mut lib,
        "create",
        "predicate",
        json!({"kind":"predicate","key":"backs",
        "label":"backs","inverse_label":"backed by","subject_kind":"concept","target_kind":"concept"}),
    );
    let mut edge = |request, from: &Value, to: &Value| {
        write(
            &mut lib,
            "relate",
            request,
            json!({"subject":from["id"],"target":to["id"],
            "predicate":"backs","qualifiers":{"scope":request},
            "evidence":[{"revision_id":from["revision_id"],"stance":"supports"}]}),
        )
    };
    let ab = edge("ab", &a, &b);
    let ab2 = edge("ab2", &a, &b);
    let bc = edge("bc", &b, &c);
    let ca = edge("ca", &c, &a);
    let mut args = json!({"id":a["id"],"direction":"out","predicate":"backs","depth":3});
    let all = lib.operate("connections", args.clone()).unwrap();
    let items = all["items"].as_array().unwrap();
    let mut parallel = [ab["id"].as_str().unwrap(), ab2["id"].as_str().unwrap()];
    parallel.sort();
    assert_eq!(
        items
            .iter()
            .map(|e| e["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec![
            parallel[0],
            parallel[1],
            bc["id"].as_str().unwrap(),
            ca["id"].as_str().unwrap()
        ]
    );
    assert_eq!(items[2]["depth"], 2);
    assert_eq!(items[2]["path"][0]["id"], parallel[0]);
    assert_eq!(items[2]["path"][1]["id"], bc["id"]);
    assert_eq!(items[2]["evidence"][0]["revision_id"], b["revision_id"]);
    assert_eq!(all["truncated"], false);

    let incoming = lib
        .operate(
            "connections",
            json!({"id":c["id"],"direction":"in","depth":2}),
        )
        .unwrap();
    assert_eq!(incoming["items"][1]["path"][0]["label"], "backed by");
    assert_eq!(incoming["items"][1]["path"][0]["id"], bc["id"]);

    args["budget"] = json!(1);
    let bounded = lib.operate("connections", args).unwrap();
    assert_eq!(bounded["items"].as_array().unwrap().len(), 1);
    assert_eq!(bounded["reason"], "budget_exhausted");
    assert_eq!(bounded["truncated"], true);
    assert!(
        lib.operate("connections", json!({"id":a["id"],"depth":4}))
            .is_err()
    );
    assert!(
        lib.operate("connections", json!({"id":a["id"],"budget":501}))
            .is_err()
    );
}

#[test]
fn filters_and_visibility_precede_paging_and_budget() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let mut lib = Library::init(&root).unwrap();
    let ids = ["root", "alpha", "beta", "hidden"].map(|title| {
        write(
            &mut lib,
            "create",
            title,
            json!({"kind":"concept","title":title}),
        )["id"]
            .clone()
    });
    for key in ["backs", "ignored"] {
        write(
            &mut lib,
            "create",
            key,
            json!({"kind":"predicate","key":key,
            "label":key,"inverse_label":key,"subject_kind":"concept","target_kind":"concept"}),
        );
    }
    for (request, target, predicate, actor, review) in [
        ("visible-a", 1, "backs", "human", "accepted"),
        ("visible-b", 2, "backs", "human", "accepted"),
        ("hidden-edge", 3, "backs", "human", "accepted"),
        ("filtered-edge", 2, "ignored", "human", "accepted"),
        ("proposal", 1, "backs", "integration", "proposed"),
    ] {
        write(
            &mut lib,
            "relate",
            request,
            json!({"actor_kind":actor,"review_state":review,
            "subject":ids[0],"target":ids[target],"predicate":predicate,"qualifiers":{"scope":request}}),
        );
    }
    write(
        &mut lib,
        "update",
        "hide",
        json!({"action":"trash","id":ids[3],"expected_version":1}),
    );
    let mut query = json!({"id":ids[0],"direction":"out","basis":"authored","predicate":"backs","limit":1,"budget":2});
    let first = lib.operate("connections", query.clone()).unwrap();
    assert_eq!(first["truncated"], true);
    query["cursor"] = first["next_cursor"].clone();
    assert!(query["cursor"].is_string());
    let second = lib.operate("connections", query.clone()).unwrap();
    assert_eq!(second["truncated"], false);
    let targets = [&first["items"][0]["target"], &second["items"][0]["target"]];
    assert!(targets.contains(&&ids[1]) && targets.contains(&&ids[2]));
    let mut mismatched = query.clone();
    mismatched["predicate"] = json!("ignored");
    assert!(lib.operate("connections", mismatched).is_err());

    write(
        &mut lib,
        "update",
        "show",
        json!({"action":"restore","id":ids[3],"expected_version":1}),
    );
    assert!(lib.operate("connections", query).is_err());
    let restored = lib
        .operate(
            "connections",
            json!({"id":ids[0],"predicate":"backs","limit":100}),
        )
        .unwrap();
    assert!(
        restored["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["target"] == ids[3])
    );
}
