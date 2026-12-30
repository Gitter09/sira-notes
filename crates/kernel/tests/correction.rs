use kernel::{CaptureManifest, Error, Library};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, sync::Barrier, thread};

fn media() -> (CaptureManifest, [PathBuf; 2]) {
    let manifest =
        CaptureManifest::parse(include_str!("../../../fixtures/capture-media-v1.json")).unwrap();
    let paths = ["photo.png", "audio.wav"].map(|name| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/media")
            .join(name)
    });
    (manifest, paths)
}

fn replacement() -> Value {
    json!({
        "comment": "Corrected explanation",
        "url": "https://example.org/corrected",
        "reading_context": {"location": "p. 24"}
    })
}

fn assert_follow_up(phone: &mut Library, original: &CaptureManifest) {
    let replacement = replacement();
    let result = phone
        .correct_capture(original, &replacement, "correct")
        .unwrap();
    assert_ne!(result.id, original.id);
    assert_eq!(result.version, 1);
    assert_eq!(
        phone
            .correct_capture(original, &replacement, "correct")
            .unwrap(),
        result
    );
    let follow_up = phone.read_capture(&result.id).unwrap();
    let mut metadata = replacement;
    metadata["derived_from"] = json!(original.id);
    assert_eq!(follow_up.metadata, metadata);
    assert!(follow_up.assets.is_empty());
    assert_eq!(
        phone.read_capture(&original.id).unwrap().digest().unwrap(),
        original.digest().unwrap()
    );
    assert_eq!(
        phone.pending_transfers(0, None).unwrap().ids,
        [original.id.clone(), result.id]
    );
}

#[test]
fn unsent_correction_revises_metadata_without_changing_media() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("phone");
    let mut phone = Library::init(&root).unwrap();
    let (mut original, paths) = media();
    let source = uuid::Uuid::now_v7().to_string();
    original.metadata["derived_from"] = json!(source);
    let saved = phone.save_capture(&original, &paths, "save").unwrap();
    let replacement = replacement();
    let corrected = phone
        .correct_capture(&original, &replacement, "correct")
        .unwrap();
    assert_eq!(corrected.id, saved.id);
    assert_eq!(corrected.version, saved.version + 1);

    assert_eq!(phone.save_capture(&original, &[], "save").unwrap(), saved);
    assert_eq!(
        phone
            .correct_capture(&original, &replacement, "correct")
            .unwrap(),
        corrected
    );
    assert!(matches!(
        phone.correct_capture(&original, &json!({"comment": "Stale edit"}), "stale"),
        Err(Error::Conflict(_))
    ));

    let current = phone.read_capture(&original.id).unwrap();
    assert_ne!(current.digest().unwrap(), original.digest().unwrap());
    let mut expected = original.clone();
    expected.metadata = replacement;
    expected.metadata["derived_from"] = json!(source);
    assert_eq!(current.digest().unwrap(), expected.digest().unwrap());
    for (asset, path) in current.assets.iter().zip(paths) {
        assert_eq!(
            fs::read(root.join("assets").join(&asset.digest)).unwrap(),
            fs::read(path).unwrap()
        );
    }
    assert_eq!(phone.pending_transfers(0, None).unwrap().ids, [original.id]);
}

#[test]
fn finished_claim_allows_a_follow_up_without_breaking_lost_ack_replay() {
    let dir = tempfile::tempdir().unwrap();
    let mut phone = Library::init(dir.path().join("phone")).unwrap();
    let desktop_root = dir.path().join("desktop");
    let mut desktop = Library::init(&desktop_root).unwrap();
    let (original, paths) = media();
    phone.save_capture(&original, &paths, "save").unwrap();
    let destination = desktop.id().unwrap();
    assert!(
        phone
            .claim_transfer(&original.id, &destination, false)
            .unwrap()
    );
    let receipt = desktop.import_capture(&original, &paths).unwrap();
    drop(desktop);
    phone.finish_attempt(&original.id, None).unwrap();
    assert_follow_up(&mut phone, &original);

    assert!(
        phone
            .claim_transfer(&original.id, &destination, false)
            .unwrap()
    );
    let mut desktop = Library::open(&desktop_root).unwrap();
    let retry = phone.read_capture(&original.id).unwrap();
    let replay = desktop.import_capture(&retry, &[]).unwrap();
    assert_eq!(replay, receipt);
    phone.record_receipt(&replay).unwrap();
    assert_eq!(phone.transfer_state(&original.id).unwrap(), "delivered");
    assert_eq!(desktop.list_inbox().unwrap().len(), 1);
}

#[test]
fn reassigning_a_claimed_capture_does_not_make_it_editable_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let mut phone = Library::init(dir.path().join("phone")).unwrap();
    let (original, paths) = media();
    phone.save_capture(&original, &paths, "save").unwrap();
    let destination = uuid::Uuid::now_v7().to_string();
    assert!(
        phone
            .claim_transfer(&original.id, &destination, false)
            .unwrap()
    );
    phone
        .assign_destination(&original.id, &uuid::Uuid::now_v7().to_string())
        .unwrap();
    assert_follow_up(&mut phone, &original);
}

#[test]
fn restoring_a_claimed_capture_does_not_make_it_editable_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let mut phone = Library::init(dir.path().join("phone")).unwrap();
    let (original, paths) = media();
    phone.save_capture(&original, &paths, "save").unwrap();
    let destination = uuid::Uuid::now_v7().to_string();
    assert!(
        phone
            .claim_transfer(&original.id, &destination, false)
            .unwrap()
    );
    let snapshot = dir.path().join("snapshot");
    phone.backup(&snapshot).unwrap();
    let mut restored = Library::restore(&snapshot, dir.path().join("restored")).unwrap();
    assert_follow_up(&mut restored, &original);
}

#[test]
fn upgrade_cannot_reopen_an_unknown_offer_history() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("phone");
    let mut phone = Library::init(&root).unwrap();
    let (original, paths) = media();
    phone.save_capture(&original, &paths, "save").unwrap();
    drop(phone);
    rusqlite::Connection::open(root.join("library.sqlite3"))
        .unwrap()
        .execute_batch("ALTER TABLE outbox DROP COLUMN frozen; PRAGMA user_version=4;")
        .unwrap();
    let mut upgraded = Library::open(&root).unwrap();
    assert_follow_up(&mut upgraded, &original);
}

#[test]
fn failed_correction_rolls_back_the_manifest_and_search_index() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("phone");
    let mut phone = Library::init(&root).unwrap();
    let (original, paths) = media();
    phone.save_capture(&original, &paths, "save").unwrap();
    let db = rusqlite::Connection::open(root.join("library.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER interrupted BEFORE INSERT ON requests BEGIN SELECT RAISE(ABORT,'interrupted'); END;").unwrap();
    assert!(
        phone
            .correct_capture(&original, &replacement(), "edit")
            .is_err()
    );
    assert_eq!(
        phone.read_capture(&original.id).unwrap().digest().unwrap(),
        original.digest().unwrap()
    );
    let indexed = |term| {
        db.query_row(
            "SELECT count(*) FROM search_fts WHERE search_fts MATCH ?1",
            [term],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
    };
    assert_eq!(indexed("Synthetic"), 1);
    assert_eq!(indexed("Corrected"), 0);
    db.execute_batch("DROP TRIGGER interrupted").unwrap();
    phone
        .correct_capture(&original, &replacement(), "edit")
        .unwrap();
    assert_eq!(indexed("Synthetic"), 0);
    assert_eq!(indexed("Corrected"), 1);
}

#[test]
fn claim_and_correction_from_separate_handles_have_a_serial_order() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("phone");
    let mut editor = Library::init(&root).unwrap();
    let claimant = Library::open(&root).unwrap();
    let (original, paths) = media();
    let saved = editor.save_capture(&original, &paths, "save").unwrap();
    let replacement = replacement();
    let destination = uuid::Uuid::now_v7().to_string();
    let start = Barrier::new(2);
    let (claimed, result) = thread::scope(|scope| {
        let start = &start;
        let id = &original.id;
        let claim = scope.spawn(move || {
            start.wait();
            assert!(claimant.claim_transfer(id, &destination, false).unwrap());
            claimant.read_capture(id).unwrap()
        });
        start.wait();
        let result = editor
            .correct_capture(&original, &replacement, "correct")
            .unwrap();
        (claim.join().unwrap(), result)
    });

    let current = editor.read_capture(&original.id).unwrap();
    assert_eq!(claimed.digest().unwrap(), current.digest().unwrap());
    if result.id == original.id {
        assert_eq!(result.version, saved.version + 1);
        let mut expected = original.clone();
        expected.metadata = replacement;
        assert_eq!(claimed.digest().unwrap(), expected.digest().unwrap());
        assert_eq!(
            editor.pending_transfers(0, None).unwrap().ids,
            [original.id]
        );
    } else {
        assert_eq!(claimed.digest().unwrap(), original.digest().unwrap());
        assert_follow_up(&mut editor, &original);
        assert_eq!(
            editor.read_capture(&result.id).unwrap().metadata["derived_from"],
            json!(original.id)
        );
    }
}
