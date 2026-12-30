mod common;

use std::{fs, path::Path};

use kernel::{CaptureManifest, Library};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn rewrite_manifest(root: &Path, edit: impl FnOnce(&mut Value)) {
    let path = root.join("manifest.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    edit(&mut manifest);
    fs::write(path, serde_json::to_vec(&manifest).unwrap()).unwrap();
}

fn rewrite_row(root: &Path, name: &str, mut edit: impl FnMut(&mut Value)) {
    let path = root.join(name);
    let mut out = Vec::new();
    for line in fs::read_to_string(&path).unwrap().lines() {
        let mut row: Value = serde_json::from_str(line).unwrap();
        edit(&mut row);
        serde_json::to_writer(&mut out, &row).unwrap();
        out.push(b'\n');
    }
    fs::write(path, &out).unwrap();
    rewrite_manifest(root, |manifest| {
        manifest["files"][name]["size_bytes"] = json!(out.len().to_string());
        manifest["files"][name]["sha256"] = json!(hex::encode(Sha256::digest(&out)));
    });
}

#[test]
fn lossless_restore_preserves_receipts_history_assets_and_search() {
    let temp = tempfile::tempdir().unwrap();
    let mut active = Library::init(temp.path().join("active")).unwrap();
    let media =
        CaptureManifest::parse(include_str!("../../../fixtures/capture-media-v1.json")).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/media");
    let media_paths = [fixtures.join("photo.png"), fixtures.join("audio.wav")];
    active.save_capture(&media, &media_paths, "media").unwrap();
    active.file_capture(&media.id, 1, "file-media").unwrap();
    let request = json!({"client_id":"m4-test","request_id":"note","kind":"note","title":"Résumé","text":"packet resolver"});
    let note = active.operate("create", request.clone()).unwrap();
    active
        .operate(
            "update",
            json!({
                "client_id":"m4-test","request_id":"edit","action":"edit","id":note["block_id"],
                "expected_version":1,"note_version":note["version"],"text":"packet cache λ"
            }),
        )
        .unwrap();
    let historic = json!({"id":note["id"],"revision_id":note["revision_id"]});
    let before = active.operate("read", historic.clone()).unwrap();
    let search = json!({"text":"packet"});
    let hits = active.operate("search", search.clone()).unwrap();
    assert!(!hits["items"].as_array().unwrap().is_empty());
    let export = temp.path().join("export");
    let manifest = active.export(&export, false).unwrap();
    let target = temp.path().join("restored");
    let mut restored = Library::import(&export, &target).unwrap();
    assert_eq!(restored.id().unwrap(), active.id().unwrap());
    assert_eq!(restored.operate("create", request).unwrap(), note);
    assert_eq!(restored.operate("read", historic).unwrap(), before);
    assert_eq!(restored.operate("search", search).unwrap(), hits);
    assert!(restored.pending_transfers(0, None).unwrap().ids.is_empty());
    let again = temp.path().join("again");
    assert_eq!(restored.export(&again, false).unwrap(), manifest);
    for (name, file) in manifest["files"].as_object().unwrap() {
        let original = fs::read(export.join(name)).unwrap();
        assert_eq!(
            hex::encode(Sha256::digest(&original)),
            file["sha256"].as_str().unwrap()
        );
        assert_eq!(original, fs::read(again.join(name)).unwrap());
    }
    let markdown = temp.path().join("markdown");
    restored.export(&markdown, true).unwrap();
    for asset in media.assets {
        let relative = Path::new("assets").join(asset.digest);
        assert_eq!(
            fs::read(markdown.join(&relative)).unwrap(),
            fs::read(export.join(relative)).unwrap()
        );
    }
    assert!(Library::import(&markdown, &temp.path().join("not-a-backup")).is_err());
}

#[test]
fn restore_rejects_hostile_inputs_even_with_updated_checksums() {
    let temp = tempfile::tempdir().unwrap();
    let active_path = temp.path().join("active");
    let mut active = Library::init(&active_path).unwrap();
    let note = active
        .operate(
            "create",
            json!({"client_id":"a","request_id":"n","kind":"note","text":"λ"}),
        )
        .unwrap();
    let restored = temp.path().join("restored");
    let format = temp.path().join("format");
    active.export(&format, false).unwrap();
    rewrite_manifest(&format, |manifest| manifest["format_version"] = json!(2));
    assert!(matches!(
        Library::import(&format, &restored),
        Err(kernel::Error::Unsupported(_))
    ));
    assert!(!restored.exists());

    let hostile = temp.path().join("hostile");
    active.export(&hostile, false).unwrap();
    rewrite_manifest(&hostile, |manifest| {
        let entry = manifest["files"]["blocks.jsonl"].clone();
        manifest["files"]["../blocks.jsonl"] = entry;
    });
    assert!(Library::import(&hostile, &restored).is_err());
    assert!(!restored.exists());

    let decimal = temp.path().join("decimal");
    active.export(&decimal, false).unwrap();
    rewrite_row(&decimal, "blocks.jsonl", |row| {
        row["position"] = json!("00")
    });
    assert!(Library::import(&decimal, &restored).is_err());
    assert!(!restored.exists());

    // A valid FK is insufficient: the snapshot's ownership must match the live tree.
    let other = active
        .operate(
            "create",
            json!({"client_id":"a","request_id":"other","kind":"note","text":"other"}),
        )
        .unwrap();
    let graph = temp.path().join("graph");
    active.export(&graph, false).unwrap();
    rewrite_row(&graph, "blocks.jsonl", |row| {
        if row["id"] == note["block_id"] {
            row["parent_id"] = other["id"].clone();
            row["position"] = json!("1");
        }
    });
    assert!(Library::import(&graph, &restored).is_err());
    assert!(!restored.exists());
    assert!(Library::import(&graph, &active_path).is_err());
    assert_eq!(
        active.operate("read", json!({"id":note["id"]})).unwrap()["id"],
        note["id"]
    );
}

#[test]
fn a_checksummed_invalid_selector_or_foreign_key_still_fails() {
    let temp = tempfile::tempdir().unwrap();
    let mut active = Library::init(temp.path().join("active")).unwrap();
    let source = active
        .operate(
            "create",
            json!({
                "client_id":"fixture", "request_id":"source", "kind":"source",
                "text":"λ", "selector":{"v":1,"kind":"text","start_byte":0,"end_byte":2,"quote":"λ"}
            }),
        )
        .unwrap();
    let clean = temp.path().join("clean");
    active.export(&clean, false).unwrap();
    let restored = temp.path().join("restored");
    let mut copy = Library::import(&clean, &restored).unwrap();
    assert_eq!(
        copy.operate("read", json!({"id":source["excerpt_id"]}))
            .unwrap()["verified"],
        true
    );

    let bad = temp.path().join("bad-selector");
    active.export(&bad, false).unwrap();
    rewrite_row(&bad, "anchors.jsonl", |row| {
        row["selector_json"] =
            json!(r#"{"v":1,"kind":"text","start_byte":1,"end_byte":2,"quote":"λ"}"#);
    });
    let dest = temp.path().join("discard");
    assert!(Library::import(&bad, &dest).is_err());
    assert!(!dest.exists());

    let bad = temp.path().join("bad-fk");
    active.export(&bad, false).unwrap();
    rewrite_row(&bad, "anchors.jsonl", |row| {
        row["target_revision"] = json!("01944160-0000-7000-8000-000000000000");
    });
    assert!(Library::import(&bad, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn restore_preserves_review_provenance_and_rejects_forged_relations() {
    let temp = tempfile::tempdir().unwrap();
    let mut active = Library::init(temp.path().join("active")).unwrap();
    let mut create = |input| active.operate("create", input).unwrap();
    let subject =
        create(json!({"client_id":"human","request_id":"s","kind":"concept","title":"Subject"}));
    let target =
        create(json!({"client_id":"human","request_id":"t","kind":"concept","title":"Target"}));
    let predicate = create(json!({
        "client_id":"human","request_id":"p","kind":"predicate","key":"links",
        "label":"links","inverse_label":"linked by"
    }));
    let mut assertion = json!({
        "client_id":"model","actor_kind":"model","request_id":"r","subject":subject["id"],
        "predicate":"about","target":target["id"],"review_state":"proposed",
        "valid_from":"2026-12-27T00:00:00Z"
    });
    let proposed = active.operate("relate", assertion.clone()).unwrap();
    assertion["request_id"] = json!("invalid-endpoint");
    assertion["target"] = predicate["id"].clone();
    assert!(active.operate("relate", assertion).is_err());

    active
        .operate(
            "update",
            json!({
                "client_id":"human","request_id":"review","action":"accept","id":proposed["id"],
                "expected_version":1
            }),
        )
        .unwrap();

    let export = temp.path().join("export");
    active.export(&export, false).unwrap();
    let clean = Library::import(&export, &temp.path().join("clean")).unwrap();
    let again = temp.path().join("again");
    clean.export(&again, false).unwrap();
    let original = fs::read(export.join("relations.jsonl")).unwrap();
    assert_eq!(fs::read(again.join("relations.jsonl")).unwrap(), original);
    let relation: Value = serde_json::from_slice(&original).unwrap();
    assert_eq!(relation["review_state"], "accepted");
    assert_ne!(relation["origin_actor"], relation["reviewer"]);
    assert!(relation["reviewer"].is_string());

    for (field, value) in [
        ("reviewer", Value::Null),
        ("reviewer", relation["origin_actor"].clone()),
        ("review_state", json!("proposed")),
        ("valid_from", json!("2026-12-27T01:00:00+01:00")),
        ("target", predicate["id"].clone()),
        ("target", proposed["id"].clone()),
    ] {
        rewrite_row(&export, "relations.jsonl", |row| row[field] = value.clone());
        let dest = temp.path().join("forged");
        assert!(Library::import(&export, &dest).is_err(), "{field}={value}");
        assert!(!dest.exists());
        fs::write(export.join("relations.jsonl"), &original).unwrap();
    }
}

#[test]
fn restore_checks_change_item_versions_and_keeps_unchanged_reuses() {
    let temp = tempfile::tempdir().unwrap();
    let mut active = Library::init(temp.path().join("active")).unwrap();
    let input = |request_id| {
        json!({
            "client_id":"fixture","request_id":request_id,"kind":"source",
            "url":"https://example.test/restore","text":"original"
        })
    };
    let source = active.operate("create", input("original")).unwrap();
    let reused = active.operate("create", input("reused")).unwrap();
    assert_eq!(source["id"], reused["id"]);
    assert_eq!(source["version"], reused["version"]);
    active
        .operate(
            "update",
            json!({
                "client_id":"fixture","request_id":"revise","action":"revise_source",
                "id":source["id"],"expected_version":1,"text":"revised"
            }),
        )
        .unwrap();

    let export = temp.path().join("export");
    active.export(&export, false).unwrap();
    Library::import(&export, &temp.path().join("restored")).unwrap();
    let original = fs::read(export.join("change_items.jsonl")).unwrap();
    let changes = fs::read(export.join("changes.jsonl")).unwrap();
    for (seq, old, new) in [
        ("2", json!("1"), "2"),  // References a future revision.
        ("3", Value::Null, "2"), // Drops the predecessor.
        ("3", json!("2"), "1"),  // Reverses the transition.
        ("3", json!("1"), "1"),  // Hides a new revision as an unchanged reuse.
    ] {
        for name in ["change_items.jsonl", "changes.jsonl"] {
            rewrite_row(&export, name, |row| {
                if row["seq"] == seq {
                    row["old_version"] = old.clone();
                    row["new_version"] = json!(new);
                }
            });
        }
        let dest = temp.path().join("forged");
        assert!(Library::import(&export, &dest).is_err(), "sequence {seq}");
        assert!(!dest.exists());
        fs::write(export.join("change_items.jsonl"), &original).unwrap();
        fs::write(export.join("changes.jsonl"), &changes).unwrap();
    }
}

#[test]
fn restore_preserves_a_migrated_v1_sequence_baseline() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("v1");
    fs::create_dir_all(root.join("assets")).unwrap();
    drop(common::seed_v1_db(
        &root.join("library.sqlite3"),
        "01944160-0000-7000-8000-000000000009",
        12,
    ));
    let mut active = Library::open(&root).unwrap();

    let empty = temp.path().join("empty");
    assert_eq!(
        active.export(&empty, false).unwrap()["commit_sequence"],
        "12"
    );
    Library::import(&empty, &temp.path().join("empty-copy")).unwrap();
    active
        .operate(
            "create",
            json!({
                "client_id":"fixture","request_id":"first","kind":"concept","title":"First change"
            }),
        )
        .unwrap();
    let export = temp.path().join("export");
    assert_eq!(
        active.export(&export, false).unwrap()["commit_sequence"],
        "13"
    );
    Library::import(&export, &temp.path().join("restored")).unwrap();
}

#[cfg(unix)]
#[test]
fn restore_refuses_symlinked_source_parents() {
    #[cfg(target_os = "macos")]
    let temp = tempfile::tempdir_in("/tmp").unwrap();
    #[cfg(not(target_os = "macos"))]
    let temp = tempfile::tempdir().unwrap();
    let active = Library::init(temp.path().join("active")).unwrap();
    let parent = temp.path().join("parent");
    fs::create_dir(&parent).unwrap();
    active.export(&parent.join("export"), false).unwrap();
    let link = temp.path().join("link");
    std::os::unix::fs::symlink(&parent, &link).unwrap();
    let dest = temp.path().join("restored");
    assert!(Library::import(&link.join("export"), &dest).is_err());
    assert!(!dest.exists());
    Library::import(&parent.join("export"), &dest).unwrap();
}

#[test]
fn restore_rejects_nonobject_revision_metadata() {
    let temp = tempfile::tempdir().unwrap();
    let mut active = Library::init(temp.path().join("active")).unwrap();
    let note = active
        .operate(
            "create",
            json!({
                "client_id":"fixture","request_id":"note","kind":"note","text":"body"
            }),
        )
        .unwrap();
    let export = temp.path().join("export");
    active.export(&export, false).unwrap();
    rewrite_row(&export, "revisions.jsonl", |row| {
        if row["id"] == note["revision_id"] {
            row["metadata"] = json!("[]");
        }
    });
    let dest = temp.path().join("restored");
    assert!(Library::import(&export, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn restore_refuses_damaged_and_symlinked_media() {
    let temp = tempfile::tempdir().unwrap();
    let mut active = Library::init(temp.path().join("active")).unwrap();
    let media =
        CaptureManifest::parse(include_str!("../../../fixtures/capture-media-v1.json")).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/media");
    active
        .save_capture(
            &media,
            &[fixtures.join("photo.png"), fixtures.join("audio.wav")],
            "media",
        )
        .unwrap();
    let export = temp.path().join("export");
    let dest = temp.path().join("restore");
    active.export(&export, false).unwrap();
    let path = export.join("assets").join(&media.assets[0].digest);
    let original = fs::read(&path).unwrap();
    let mut damaged = original.clone();
    damaged[0] ^= 1;
    fs::write(&path, damaged).unwrap();
    assert!(Library::import(&export, &dest).is_err());
    assert!(!dest.exists());
    #[cfg(unix)]
    {
        let outside = temp.path().join("outside");
        fs::write(&outside, original).unwrap();
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(outside, path).unwrap();
        assert!(Library::import(&export, &dest).is_err());
        assert!(!dest.exists());
    }
}
