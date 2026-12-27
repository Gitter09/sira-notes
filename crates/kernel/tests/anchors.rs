use kernel::{Asset, CaptureManifest, Library, Result};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

fn write(lib: &mut Library, op: &str, mut input: Value) -> Result<Value> {
    input["client_id"] = json!("anchor-tests");
    input["request_id"] = json!(Uuid::now_v7().to_string());
    lib.operate(op, input)
}

#[test]
fn timestamp_saves_share_only_the_provider_media_identity() {
    let root = tempfile::tempdir().unwrap();
    let mut lib = Library::init(root.path()).unwrap();
    let first_url = "https://www.youtube.com/watch?v=dns&t=30&list=lesson";
    let second_url = "https://www.youtube.com/watch?v=dns&t=90&list=lesson";
    let first = write(
        &mut lib,
        "capture",
        json!({
            "kind":"source", "url":first_url,
            "selector":{"v":1,"kind":"time","start_ms":30000}, "comment":"First question"
        }),
    )
    .unwrap();
    let second = write(
        &mut lib,
        "capture",
        json!({
            "kind":"source", "url":second_url,
            "selector":{"v":1,"kind":"time","start_ms":90000,"end_ms":91000}
        }),
    )
    .unwrap();
    assert_eq!(first["source_id"], second["source_id"]);
    assert_eq!(first["source_revision"], second["source_revision"]);
    assert_ne!(first["excerpt_id"], second["excerpt_id"]);
    let read = lib
        .operate("read", json!({"id":second["excerpt_id"]}))
        .unwrap();
    assert_eq!(read["selector"]["start_ms"], 90000);
    assert_eq!(read["metadata"]["url"], second_url);
    let source = lib
        .operate("read", json!({"id":first["source_id"]}))
        .unwrap();
    assert_eq!(source["metadata"]["url"], first_url);

    let different = write(
        &mut lib,
        "create",
        json!({
            "kind":"source", "url":"https://www.youtube.com/watch?v=dns&t=90&list=other"
        }),
    )
    .unwrap();
    assert_ne!(first["source_id"], different["id"]);
    for host in ["example.org", "www.youtube.com.example.org"] {
        let save = |lib: &mut Library, t| {
            write(
                lib,
                "create",
                json!({
                    "kind":"source", "url":format!("https://{host}/watch?v=dns&t={t}")
                }),
            )
            .unwrap()
        };
        assert_ne!(save(&mut lib, 30)["id"], save(&mut lib, 90)["id"]);
    }
    for selector in [
        json!({"v":1,"kind":"time","start_ms":-1}),
        json!({"v":1,"kind":"time","start_ms":5,"end_ms":5}),
    ] {
        let error = write(
            &mut lib,
            "create",
            json!({
                "kind":"excerpt","target_revision":first["source_revision"],"selector":selector
            }),
        )
        .unwrap_err();
        assert_eq!(error.code(), "invalid_input");
    }
}

#[test]
fn stale_recapture_cannot_revert_a_revised_source() {
    let root = tempfile::tempdir().unwrap();
    let mut lib = Library::init(root.path()).unwrap();
    let url = "https://example.org/article";
    let first = write(
        &mut lib,
        "create",
        json!({"kind":"source","url":url,"text":"old","title":"Old","media_kind":"web"}),
    )
    .unwrap();
    let revised = write(
        &mut lib,
        "update",
        json!({
            "action":"revise_source","id":first["id"],"expected_version":1,
            "text":"new","title":"New","media_kind":"text"
        }),
    )
    .unwrap();
    for (field, value) in [("text", "old"), ("title", "Old"), ("media_kind", "web")] {
        let mut input = json!({"kind":"source","url":url});
        input[field] = json!(value);
        assert_eq!(
            write(&mut lib, "capture", input).unwrap_err().code(),
            "conflict"
        );
    }
    let matching = write(
        &mut lib,
        "capture",
        json!({"kind":"source","url":url,"text":"new","title":"New","media_kind":"text"}),
    )
    .unwrap();
    assert_eq!(matching["source_revision"], revised["revision_id"]);
    let current = lib.operate("read", json!({"id":first["id"]})).unwrap();
    assert_eq!(current["content"], "new");
    assert_eq!(current["title"], "New");
}

#[test]
fn recapture_keeps_the_source_url_and_existing_comments() {
    let root = tempfile::tempdir().unwrap();
    let mut lib = Library::init(root.path()).unwrap();
    let first_url = "https://www.youtube.com/watch?v=dns&t=30";
    let next_url = "https://www.youtube.com/watch?v=dns&t=90";
    let first = write(
        &mut lib,
        "create",
        json!({"kind":"source","url":first_url,"comment":"Original source comment"}),
    )
    .unwrap();
    let excerpt = write(
        &mut lib,
        "capture",
        json!({
            "kind":"source","url":first_url,"comment":"Original excerpt comment",
            "selector":{"v":1,"kind":"time","start_ms":30000}
        }),
    )
    .unwrap();
    let next = write(
        &mut lib,
        "capture",
        json!({"kind":"source","url":next_url,"comment":"Another source comment"}),
    )
    .unwrap();
    assert_eq!(next["source_id"], first["source_id"]);
    let current = lib.operate("read", json!({"id":first["id"]})).unwrap();
    assert_eq!(current["metadata"]["url"], first_url);
    assert_eq!(current["metadata"]["comment"], "Original source comment");
    assert_eq!(
        current["metadata"]["comments"],
        json!(["Original source comment", "Another source comment"])
    );
    let original_excerpt = lib.operate("read", json!({"id":excerpt["id"]})).unwrap();
    assert_eq!(
        original_excerpt["target_revision"],
        first["source_revision"]
    );
    assert_eq!(original_excerpt["content"], "Original excerpt comment");
}

#[test]
fn utf8_quotes_are_pinned_to_their_saved_revision() {
    let root = tempfile::tempdir().unwrap();
    let mut lib = Library::init(root.path()).unwrap();
    let quote = json!({"v":1,"kind":"text","start_byte":1,"end_byte":5,"quote":"🦀","prefix":"a","suffix":"b"});
    let source = write(&mut lib, "create", json!({"kind":"source","text":"a🦀b"})).unwrap();
    for selector in [
        json!({"v":1,"kind":"text","start_byte":2,"end_byte":6,"quote":"🦀"}),
        json!({"v":1,"kind":"text","start_byte":1,"end_byte":5,"quote":"🦀","prefix":"z"}),
    ] {
        assert_eq!(
            write(
                &mut lib,
                "create",
                json!({
                    "kind":"excerpt","target_revision":source["source_revision"],"selector":selector
                })
            )
            .unwrap_err()
            .code(),
            "invalid_input"
        );
    }
    let excerpt = write(
        &mut lib,
        "create",
        json!({
            "kind":"excerpt","target_revision":source["source_revision"],"selector":quote
        }),
    )
    .unwrap();
    let read = |lib: &mut Library| lib.operate("read", json!({"id":excerpt["id"]})).unwrap();
    assert_eq!(read(&mut lib)["verified"], true);
    assert_eq!(read(&mut lib)["stale"], false);
    let edited = write(
        &mut lib,
        "update",
        json!({
            "action":"revise_source","id":source["id"],"expected_version":1,"text":"changed"
        }),
    )
    .unwrap();
    assert_ne!(edited["revision_id"], source["source_revision"]);
    let old = read(&mut lib);
    assert_eq!(old["stale"], true);
    assert_eq!(old["target_revision"], source["source_revision"]);
    assert_eq!(old["selector"], quote);
    let old_source = lib
        .operate(
            "read",
            json!({"id":source["id"],"revision_id":old["target_revision"]}),
        )
        .unwrap();
    assert_eq!(old_source["content"], "a🦀b");
    assert_eq!(
        write(
            &mut lib,
            "update",
            json!({
                "action":"revise_source","id":source["id"],"expected_version":1,"text":"outdated"
            })
        )
        .unwrap_err()
        .code(),
        "conflict"
    );
    let remote = write(
        &mut lib,
        "create",
        json!({
            "kind":"source","url":"https://example.org/article","selector":quote
        }),
    )
    .unwrap();
    assert_eq!(
        lib.operate("read", json!({"id":remote["id"]})).unwrap()["verified"],
        false
    );
}

#[test]
fn promotion_preserves_mixed_originals_and_creates_page_and_image_excerpts() {
    let temp = tempfile::tempdir().unwrap();
    let mut lib = Library::init(temp.path().join("library")).unwrap();
    let mut files = Vec::new();
    let mut assets = Vec::new();
    for (position, (role, media_type, bytes)) in [
        ("photo", "image/png", b"synthetic image".as_slice()),
        ("audio", "audio/ogg", b"synthetic audio".as_slice()),
    ]
    .into_iter()
    .enumerate()
    {
        let file = temp.path().join(role);
        std::fs::write(&file, bytes).unwrap();
        files.push(file);
        assets.push(Asset {
            position: position as u32,
            role: role.into(),
            media_type: media_type.into(),
            size_bytes: bytes.len() as u64,
            digest: hex::encode(Sha256::digest(bytes)),
        });
    }
    let manifest = CaptureManifest {
        payload_version: 1,
        id: Uuid::now_v7().to_string(),
        origin_device: Uuid::now_v7().to_string(),
        captured_at: "2026-12-27T12:00:00Z".into(),
        metadata: json!({"comment":"Captured context","url":"https://example.org/book"}),
        assets,
    };
    let saved = lib.save_capture(&manifest, &files, "save").unwrap();
    let image = json!({"v":1,"kind":"image","x":0.25,"y":0,"width":0.75,"height":0.5});
    let page = json!({"v":1,"kind":"pdf","page":1,"rects":[{"x":0,"y":0,"width":1,"height":1}]});
    let promoted = write(
        &mut lib,
        "capture",
        json!({
            "kind":"promote","capture_id":saved.id,"selectors":[image,page]
        }),
    )
    .unwrap();
    let old = lib.read_capture(&saved.id).unwrap();
    assert_eq!(old.digest().unwrap(), manifest.digest().unwrap());
    let source = lib
        .operate("read", json!({"id":promoted["source_id"]}))
        .unwrap();
    assert_eq!(source["metadata"]["derived_from"], saved.id);
    for (id, selector) in promoted["excerpt_ids"]
        .as_array()
        .unwrap()
        .iter()
        .zip([image, page.clone()])
    {
        let excerpt = lib.operate("read", json!({"id":id})).unwrap();
        assert_eq!(excerpt["selector"], selector);
        assert_eq!(excerpt["target_revision"], promoted["source_revision"]);
        assert_eq!(excerpt["metadata"]["derived_from"], saved.id);
    }
    assert_eq!(promoted["excerpt_ids"].as_array().unwrap().len(), 2);
    for selector in [
        json!({"v":1,"kind":"pdf","page":0}),
        json!({"v":1,"kind":"image","x":0.5,"y":0,"width":0.75,"height":1}),
    ] {
        assert_eq!(write(&mut lib, "create", json!({
            "kind":"excerpt","target_revision":promoted["source_revision"],"selector":selector
        })).unwrap_err().code(), "invalid_input");
    }
    let updated = write(
        &mut lib,
        "update",
        json!({
            "action":"revise_source","id":promoted["source_id"],"expected_version":1,
            "asset_digest":manifest.assets[0].digest
        }),
    )
    .unwrap();
    let db = rusqlite::Connection::open(temp.path().join("library/library.sqlite3")).unwrap();
    let assets = |rev: &Value| {
        let mut query = db
            .prepare("SELECT digest FROM revision_assets WHERE revision_id=?1 ORDER BY digest")
            .unwrap();
        query
            .query_map([rev.as_str().unwrap()], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap()
    };
    let mut originals: Vec<_> = manifest.assets.iter().map(|a| a.digest.clone()).collect();
    originals.sort();
    assert_eq!(assets(&promoted["source_revision"]), originals);
    assert_eq!(
        assets(&updated["revision_id"]),
        [manifest.assets[0].digest.clone()]
    );

    let mut followup = manifest.clone();
    followup.id = Uuid::now_v7().to_string();
    followup.metadata["comment"] = json!("Follow-up context");
    let saved_again = lib
        .save_capture(&followup, &files, "follow-up-save")
        .unwrap();
    let promoted_again = write(
        &mut lib,
        "capture",
        json!({
            "kind":"promote","capture_id":saved_again.id,"selectors":[page]
        }),
    )
    .unwrap();
    assert_eq!(promoted_again["source_id"], promoted["source_id"]);
    let current = lib
        .operate("read", json!({"id":promoted["source_id"]}))
        .unwrap();
    assert_eq!(
        current["metadata"]["capture_ids"],
        json!([saved.id, saved_again.id])
    );
    let prior = lib
        .operate("read", json!({"id":promoted["excerpt_ids"][1]}))
        .unwrap();
    assert_eq!(prior["target_revision"], promoted["source_revision"]);
    assert_eq!(prior["metadata"]["comment"], "Captured context");
}
