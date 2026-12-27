use kernel::{Error, Library};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    env,
    path::PathBuf,
    process::{self, Command},
    sync::Barrier,
    thread,
    time::Instant,
};

fn op(library: &mut Library, name: &str, args: Value) -> Value {
    library
        .operate(name, args)
        .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn write(library: &mut Library, name: &str, request: &str, mut args: Value) -> Value {
    args["client_id"] = json!("foundation");
    args["request_id"] = json!(request);
    op(library, name, args)
}

#[test]
fn mixed_library_search_pages_and_graph_paths() {
    let size = match env::var("FOUNDATION_SIZE") {
        Err(env::VarError::NotPresent) => 150,
        Ok(value) => value
            .parse::<usize>()
            .expect("FOUNDATION_SIZE must be an integer"),
        Err(error) => panic!("FOUNDATION_SIZE: {error}"),
    };
    assert!(size >= 30, "need enough objects for multiple search pages");
    let dir = tempfile::tempdir().unwrap();
    let mut library = Library::init(dir.path().join("library")).unwrap();
    write(
        &mut library,
        "create",
        "predicate",
        json!({
            "kind":"predicate","key":"prerequisite","label":"requires",
            "inverse_label":"required by","subject_kind":"concept","target_kind":"concept"
        }),
    );
    let mut notes = BTreeSet::new();
    let mut concepts = Vec::new();
    let mut edges = Vec::new();
    for i in 0..size {
        let request = format!("item-{i}");
        match i % 3 {
            0 => {
                let item = write(
                    &mut library,
                    "create",
                    &request,
                    json!({
                        "kind":"concept","title":format!("Resolver dependency {i}")
                    }),
                );
                if let Some(previous) = concepts.last() {
                    let edge = write(
                        &mut library,
                        "relate",
                        &format!("edge-{i}"),
                        json!({
                            "subject":previous,"target":item["id"],"predicate":"prerequisite"
                        }),
                    );
                    edges.push(edge["id"].clone());
                }
                concepts.push(item["id"].clone());
            }
            1 => {
                let note = write(
                    &mut library,
                    "create",
                    &request,
                    json!({
                        "kind":"note","title":format!("Resolver field notes {i}"),
                        "text":"Compare packet traces before and after the cache expires."
                    }),
                );
                notes.insert(note["id"].as_str().unwrap().to_owned());
            }
            _ => {
                write(
                    &mut library,
                    "capture",
                    &request,
                    json!({
                        "kind":"source","url":format!("https://example.org/resolver/{i}"),
                        "media_kind":"web","title":format!("Resolver reference {i}")
                    }),
                );
            }
        }
    }

    let mut query = json!({"text":"resolver","kind":"note","limit":7});
    let mut seen = BTreeSet::new();
    let mut timings = Vec::new();
    let page_count = notes.len().div_ceil(7);
    for page in 0..page_count {
        let start = Instant::now();
        let result = op(&mut library, "search", query.clone());
        timings.push(start.elapsed());
        let items = result["items"].as_array().unwrap();
        assert_eq!(items.len(), (notes.len() - page * 7).min(7));
        for item in items {
            assert!(
                seen.insert(item["id"].as_str().unwrap().to_owned()),
                "duplicate search hit"
            );
        }
        assert_eq!(result["truncated"], page + 1 < page_count);
        if page + 1 < page_count {
            assert!(result["next_cursor"].is_string());
            query["cursor"] = result["next_cursor"].clone();
        } else {
            assert!(result["next_cursor"].is_null());
        }
    }
    assert_eq!(seen, notes);

    let start = Instant::now();
    let graph = op(
        &mut library,
        "connections",
        json!({
            "id":concepts[0],"direction":"out","predicate":"prerequisite","depth":3
        }),
    );
    let graph_time = start.elapsed();
    let items = graph["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(graph["truncated"], false);
    for (i, item) in items.iter().enumerate() {
        assert_eq!(item["id"], edges[i]);
        assert_eq!(item["target"], concepts[i + 1]);
        assert_eq!(item["depth"], i + 1);
        let path = item["path"].as_array().unwrap();
        assert_eq!(
            path.iter().map(|step| &step["id"]).collect::<Vec<_>>(),
            edges[..=i].iter().collect::<Vec<_>>()
        );
    }
    let first = timings[0];
    timings.sort();
    let median = timings[timings.len() / 2];
    for (i, target) in concepts.iter().enumerate().skip(2) {
        write(
            &mut library,
            "relate",
            &format!("fan-{i}"),
            json!({"subject":concepts[0],"target":target,"predicate":"about"}),
        );
    }
    let conversation = write(
        &mut library,
        "capture",
        "conversation",
        json!({"kind":"conversation","host":"omp","profile":"local","session_id":"study","messages":[{"entry_id":"question","role":"user","text":"Why is my resolver stale?","gap":false},{"entry_id":"reply","parent_key":"question","role":"assistant","text":"Check the cached TTL.","gap":false}]}),
    );
    let fan = kernel::ClientQuery::Connections(
        json!({"id":concepts[0],"predicate":"about","direction":"out","budget":30}),
    );
    let started = Instant::now();
    let page = library.query(fan).unwrap().result;
    let fan_time = started.elapsed();
    assert_eq!(
        page["items"].as_array().unwrap().len(),
        20.min(concepts.len() - 2)
    );
    if concepts.len() > 32 {
        assert_eq!(page["reason"], "budget_exhausted");
    }
    let mut phone =
        kernel::Mirror::open(&dir.path().join("phone"), &library.id().unwrap()).unwrap();
    let started = Instant::now();
    let mut feed = kernel::MirrorFeed::default();
    let initial = feed.delta(&library, &phone.checkpoint().unwrap()).unwrap();
    phone.apply(&initial).unwrap();
    let bootstrap = started.elapsed();
    write(
        &mut library,
        "update",
        "one-edit",
        json!({"action":"edit","id":concepts[1],"expected_version":1,"title":"Changed dependency"}),
    );
    let started = Instant::now();
    let inventory = phone.checkpoint().unwrap();
    let delta = feed.delta(&library, &inventory).unwrap();
    assert!(inventory.len() < 128);
    phone.apply(&delta).unwrap();
    let refresh = started.elapsed();
    assert!(delta.len() < initial.len());
    for request in [
        json!({"operation":"read","arguments":{"id":conversation["id"]}}),
        json!({"operation":"search","arguments":{"text":"Changed dependency"}}),
        json!({"operation":"connections","arguments":{"id":concepts[0],"depth":3,"predicate":"prerequisite"}}),
    ] {
        let expected = library
            .query(serde_json::from_value(request.clone()).unwrap())
            .unwrap();
        let actual = phone
            .query(serde_json::from_value(request).unwrap())
            .unwrap();
        assert_eq!(actual.sequence, expected.sequence);
        assert_eq!(actual.result, expected.result);
    }
    let disk = dir
        .path()
        .join("phone")
        .read_dir()
        .unwrap()
        .map(|e| e.unwrap().metadata().unwrap().len())
        .sum::<u64>();
    eprintln!(
        "foundation {size}: first={first:?} median={median:?} three_hops={graph_time:?} fan={fan_time:?} bootstrap={bootstrap:?}/{}B refresh={refresh:?} inventory={}B delta={}B mirror_disk={disk}B",
        initial.len(),
        inventory.len(),
        delta.len()
    );
}

#[test]
fn concurrent_edits_publish_only_the_winner() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let mut library = Library::init(&root).unwrap();
    let note = write(
        &mut library,
        "create",
        "note",
        json!({"kind":"note","text":"Original"}),
    );
    let requests = ["primary", "secondary"].map(|title| {
        json!({
            "client_id":title,"request_id":"edit","action":"edit","id":note["id"],
            "expected_version":note["version"],"title":title
        })
    });
    let [mut a, mut b] = [Library::open(&root).unwrap(), Library::open(&root).unwrap()];
    let ready = Barrier::new(2);
    let results = thread::scope(|scope| {
        let a = scope.spawn(|| {
            ready.wait();
            a.operate("update", requests[0].clone())
        });
        let b = scope.spawn(|| {
            ready.wait();
            b.operate("update", requests[1].clone())
        });
        [a.join().unwrap(), b.join().unwrap()]
    });
    let (winner, saved) = match &results {
        [Ok(saved), Err(Error::Conflict(_))] => (0, saved),
        [Err(Error::Conflict(_)), Ok(saved)] => (1, saved),
        _ => panic!("expected exactly one winning edit: {results:?}"),
    };
    let current = op(&mut library, "read", json!({"id":note["id"]}));
    assert_eq!(current["version"], 2);
    assert_eq!(current["title"], requests[winner]["title"]);
    assert_eq!(current["revision_id"], saved["revision_id"]);
    let history = op(&mut library, "history", json!({"id":note["id"]}));
    assert_eq!(history["items"].as_array().unwrap().len(), 2);
}

#[test]
fn lost_create_reply_replays_after_reopening_and_editing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let mut library = Library::init(&root).unwrap();
    let request = json!({
        "client_id":"foundation","request_id":"lost","kind":"note",
        "title":"Resolver draft","text":"Follow the cache entry through its TTL."
    });
    drop(op(&mut library, "create", request.clone()));
    drop(library);

    let mut library = Library::open(&root).unwrap();
    let found = op(
        &mut library,
        "search",
        json!({"text":"Resolver draft","kind":"note"}),
    );
    let original = &found["items"][0];
    let edit = write(
        &mut library,
        "update",
        "edit",
        json!({
            "id":original["id"],"expected_version":1,"action":"edit","title":"Resolver final"
        }),
    );
    let replay = op(&mut library, "create", request);
    assert_eq!(replay["id"], original["id"]);
    assert_eq!(replay["version"], 1);
    let current = op(&mut library, "read", json!({"id":replay["id"]}));
    assert_eq!(current["revision_id"], edit["revision_id"]);
    assert_eq!(current["title"], "Resolver final");
    let all = op(&mut library, "search", json!({"kind":"note"}));
    assert_eq!(all["items"].as_array().unwrap().len(), 1);
}

const CHILD_DB: &str = "FOUNDATION_INTERRUPTION_DB";
const INTERRUPTED: i32 = 73;

#[test]
#[ignore = "subprocess entry point for the interruption test"]
fn exit_without_committing() {
    let Some(path) = env::var_os(CHILD_DB) else {
        return;
    };
    let db = Connection::open(PathBuf::from(path)).unwrap();
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA cache_size=1; BEGIN IMMEDIATE;")
        .unwrap();
    assert_eq!(
        db.execute(
            "UPDATE revisions SET title = 'Uncommitted resolver title', content = ?1 \
         WHERE title = 'Committed resolver title'",
            ["uncommitted packet trace ".repeat(4096)],
        )
        .unwrap(),
        1
    );
    // Exit without letting Rust or SQLite close the connection and roll back normally.
    process::exit(INTERRUPTED);
}

#[test]
fn interrupted_transaction_leaves_committed_data_and_reindex_intact() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let path = root.join("library.sqlite3");
    let mut library = Library::init(&root).unwrap();
    let note = write(
        &mut library,
        "create",
        "note",
        json!({
            "kind":"note","title":"Committed resolver title","text":"The packet trace survives."
        }),
    );
    let query = json!({"kind":"note","text":"Committed resolver title"});
    let before = op(&mut library, "search", query.clone());
    assert_eq!(before["items"][0]["id"], note["id"]);
    drop(library);

    let child = Command::new(env::current_exe().unwrap())
        .args(["--ignored", "--exact", "exit_without_committing"])
        .env(CHILD_DB, &path)
        .output()
        .unwrap();
    assert_eq!(
        child.status.code(),
        Some(INTERRUPTED),
        "child stdout: {}; stderr: {}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );

    let mut library = Library::open(&root).unwrap();
    let db = Connection::open(&path).unwrap();
    let integrity: String = db
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap();
    assert_eq!(integrity, "ok");
    assert!(
        !db.prepare("PRAGMA foreign_key_check")
            .unwrap()
            .exists([])
            .unwrap()
    );
    drop(db);
    let current = op(&mut library, "read", json!({"id":note["id"]}));
    assert_eq!(current["title"], "Committed resolver title");
    assert_eq!(current["revision_id"], note["revision_id"]);
    assert_eq!(op(&mut library, "search", query.clone()), before);
    library.reindex().unwrap();
    assert_eq!(op(&mut library, "search", query), before);
    let leaked = op(
        &mut library,
        "search",
        json!({"kind":"note","text":"Uncommitted resolver title"}),
    );
    assert_eq!(leaked["items"], json!([]));
}
