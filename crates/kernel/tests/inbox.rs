use kernel::{CaptureManifest, Library};
use serde_json::json;
use uuid::Uuid;

#[test]
fn inbox_returns_only_verified_local_media_paths() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = Library::init(dir.path()).unwrap();
    let capture =
        CaptureManifest::parse(include_str!("../../../fixtures/capture-media-v1.json")).unwrap();
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/media");
    let originals = [fixtures.join("photo.png"), fixtures.join("audio.wav")];
    lib.save_capture(&capture, &originals, "media").unwrap();

    let media = lib.inbox_media(&capture.id).unwrap();
    assert_eq!(media[1].0, "audio/wav");
    let path = &media[0].1;
    assert_eq!(
        std::fs::read(path).unwrap(),
        std::fs::read(&originals[0]).unwrap()
    );
    let mut bytes = std::fs::read(path).unwrap();
    bytes[0] ^= 1;
    std::fs::write(path, bytes).unwrap();
    assert!(lib.inbox_media(&capture.id).is_err());
}

#[test]
fn linked_phone_review_opens_with_the_correction_not_an_extracted_quote() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = Library::init(dir.path()).unwrap();
    let mut review =
        CaptureManifest::parse(include_str!("../../../fixtures/capture-v1.json")).unwrap();
    review.metadata = json!({
        "derived_from": Uuid::now_v7().to_string(),
        "comment": "Accepted synthetic OCR."
    });
    lib.save_capture(&review, &[], "review").unwrap();
    let page = lib.inbox_page(false, 0).unwrap();
    assert_eq!(page[0].text, "Accepted synthetic OCR.");
    assert!(page[0].extracted.is_empty());
}

#[test]
fn inbox_paginates_and_restores_without_changing_original() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = Library::init(dir.path()).unwrap();
    let mut capture =
        CaptureManifest::parse(include_str!("../../../fixtures/capture-v1.json")).unwrap();
    for i in 0..51 {
        capture.id = Uuid::now_v7().to_string();
        lib.save_capture(&capture, &[], &i.to_string()).unwrap();
    }
    let first = lib.inbox_page(false, 0).unwrap();
    let last = lib.inbox_page(false, 50).unwrap();
    assert_eq!(first.len(), 50);
    assert_eq!(last.len(), 1);
    assert!(!first.iter().any(|item| item.id == last[0].id));
    let id = &first[0].id;
    let digest = lib.read_capture(id).unwrap().digest().unwrap();
    lib.inbox_archive(id, true).unwrap();
    assert_eq!(lib.inbox_page(true, 0).unwrap()[0].id, *id);
    assert!(lib.inbox_page(false, 50).unwrap().is_empty());
    lib.inbox_archive(id, false).unwrap();
    assert!(lib.inbox_page(true, 0).unwrap().is_empty());
    assert_eq!(lib.read_capture(id).unwrap().digest().unwrap(), digest);
}

#[test]
fn inbox_processing_is_atomic_and_preserves_provenance() {
    let dir = tempfile::tempdir().unwrap();
    let mut lib = Library::init(dir.path()).unwrap();
    let capture =
        CaptureManifest::parse(include_str!("../../../fixtures/capture-v1.json")).unwrap();
    lib.save_capture(&capture, &[], "save").unwrap();
    let digest = capture.digest().unwrap();
    let note = lib
        .inbox_process(&capture.id, "first", "Summary", None, None)
        .unwrap();
    let before = lib.operate("read", json!({"id":note})).unwrap();
    assert!(
        lib.inbox_process(&capture.id, "uncommitted", "", Some(&note), Some(&note))
            .is_err()
    );
    assert_eq!(lib.operate("read", json!({"id":note})).unwrap(), before);
    let source = lib
        .operate(
            "create",
            json!({
                "client_id":"test", "request_id":"source", "kind":"source",
                "url":"https://example.test/inbox", "text":"source material"
            }),
        )
        .unwrap();
    let source = source["id"].as_str().unwrap();
    assert_eq!(
        lib.inbox_process(&capture.id, "second", "", Some(&note), Some(source))
            .unwrap(),
        note
    );
    let after = lib.operate("read", json!({"id":note})).unwrap();
    let serialized = after.to_string();
    assert_eq!(after["blocks"].as_array().unwrap().len(), 1);
    assert!(serialized.contains("first") && serialized.contains("second"));
    assert!(!serialized.contains("uncommitted"));
    let links = lib
        .operate("connections", json!({"id":note,"predicate":"derived_from"}))
        .unwrap()
        .to_string();
    assert!(links.contains(&capture.id) && links.contains(source));
    assert_eq!(lib.inbox_page(false, 0).unwrap()[0].id, capture.id);
    assert_eq!(
        lib.read_capture(&capture.id).unwrap().digest().unwrap(),
        digest
    );
}
