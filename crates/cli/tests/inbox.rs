mod common;

use common::{cli, invoke, request, run};
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Output, Stdio};

fn success(output: Output) -> Value {
    assert!(output.stderr.is_empty(), "{output:?}");
    common::success(output)
}

fn failure(output: Output, code: &str) {
    assert!(!output.stderr.is_empty());
    common::failure(output, code);
}

fn inbox(library: &Path) -> Value {
    success(invoke(library, &["inbox", "--json"], b""))
}

#[test]
fn lost_reply_replay_and_filing_preserve_the_original_capture() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("library");
    success(invoke(&library, &["init"], b""));
    let manifest: Value =
        serde_json::from_str(include_str!("../../../fixtures/capture-v1.json")).unwrap();
    let id = &manifest["id"];
    let capture = json!({"manifest": manifest, "staged_files": [], "request_id": "save-1"});
    let body = serde_json::to_vec(&capture).unwrap();
    let lost = run(
        cli(&library)
            .args(["capture", "--json"])
            .stdout(Stdio::null()),
        &body,
    );
    assert!(
        lost.status.success(),
        "{}",
        String::from_utf8_lossy(&lost.stderr)
    );
    assert_eq!(inbox(&library), json!([manifest]));
    let saved = success(request(&library, "capture", capture.clone()));
    assert_eq!(saved, json!({"id": id, "version": 1}));
    let mut changed = capture.clone();
    changed["manifest"]["metadata"]["comment"] = json!("Changed content");
    failure(request(&library, "capture", changed), "conflict");

    let stale = json!({"id": id, "expected_version": 2, "request_id": "file-stale"});
    failure(request(&library, "update", stale), "conflict");
    assert_eq!(inbox(&library), json!([manifest]));
    let filing = json!({"id": id, "expected_version": 1, "request_id": "file-1"});
    let filed = success(request(&library, "update", filing.clone()));
    assert_eq!(filed, json!({"id": id, "version": 2}));
    assert_eq!(success(request(&library, "update", filing)), filed);
    assert_eq!(success(request(&library, "capture", capture)), saved);
    assert_eq!(inbox(&library), json!([]));
    assert_eq!(
        success(request(&library, "read", json!({"id": id}))),
        manifest
    );
}

#[test]
fn stdin_rejects_invalid_payloads_without_saving() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("library");
    success(invoke(&library, &["init"], b""));
    for invalid in [b"".as_slice(), b"{", b"{} {}", b"\xff"] {
        failure(
            invoke(&library, &["capture", "--json"], invalid),
            "invalid_input",
        );
    }
    let manifest = include_str!("../../../fixtures/capture-v1.json");
    let duplicate = manifest.replacen('{', "{\"payload_version\":1,", 1);
    let body = format!(r#"{{"manifest":{duplicate},"staged_files":[],"request_id":"bad"}}"#);
    failure(
        invoke(&library, &["capture", "--json"], body.as_bytes()),
        "invalid_input",
    );
    assert_eq!(inbox(&library), json!([]));
}

#[test]
fn backup_and_restore_retain_the_capture() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("original");
    let snapshot = temp.path().join("snapshot");
    let restored = temp.path().join("restored");
    let original = success(invoke(&library, &["init"], b""));
    let manifest: Value =
        serde_json::from_str(include_str!("../../../fixtures/capture-v1.json")).unwrap();
    success(request(
        &library,
        "capture",
        json!({"manifest": manifest, "staged_files": [], "request_id": "backup-save"}),
    ));
    success(invoke(
        &library,
        &["backup", snapshot.to_str().unwrap()],
        b"",
    ));
    let restored_identity = success(invoke(
        &restored,
        &["restore", snapshot.to_str().unwrap()],
        b"",
    ));
    assert_eq!(restored_identity, original);
    assert_eq!(inbox(&restored), json!([manifest]));
}

#[test]
fn inbox_keeps_media_roles_and_uses_commit_order() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("library");
    success(invoke(&library, &["init"], b""));
    let media: Value =
        serde_json::from_str(include_str!("../../../fixtures/capture-media-v1.json")).unwrap();
    let photo = library.join("staging").join("photo.png");
    let audio = library.join("staging").join("audio.wav");
    std::fs::write(&photo, include_bytes!("../../../fixtures/media/photo.png")).unwrap();
    std::fs::write(&audio, include_bytes!("../../../fixtures/media/audio.wav")).unwrap();
    success(request(
        &library,
        "capture",
        json!({
            "manifest": media, "staged_files": [photo, audio], "request_id": "media"
        }),
    ));

    let mut text: Value =
        serde_json::from_str(include_str!("../../../fixtures/capture-v1.json")).unwrap();
    text["id"] = json!("01944160-0000-7000-8000-000000000099");
    text["captured_at"] = json!("2025-02-03T09:00:00Z");
    success(request(
        &library,
        "capture",
        json!({
            "manifest": text, "staged_files": [], "request_id": "text"
        }),
    ));
    assert_eq!(inbox(&library), json!([media, text]));
}
