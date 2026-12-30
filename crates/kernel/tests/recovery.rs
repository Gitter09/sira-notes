mod common;

use std::{fs, path::Path, sync::Barrier, thread};

use kernel::{CaptureManifest, Error, Library, Mirror, MirrorFeed};
use rusqlite::Connection;
use serde_json::json;
use tempfile::tempdir;

const MEDIA: [&[u8]; 2] = [
    include_bytes!("../../../fixtures/media/photo.png"),
    include_bytes!("../../../fixtures/media/audio.wav"),
];

fn media() -> CaptureManifest {
    CaptureManifest::parse(include_str!("../../../fixtures/capture-media-v1.json")).unwrap()
}

fn save(library: &mut Library, root: &Path, manifest: &CaptureManifest) {
    let files = [root.join("staging/写真.png"), root.join("staging/録音.wav")];
    for (file, bytes) in files.iter().zip(MEDIA) {
        fs::write(file, bytes).unwrap();
    }
    library
        .save_capture(manifest, &files, &manifest.id)
        .unwrap();
}

fn check_media(root: &Path, manifest: &CaptureManifest) {
    for (asset, bytes) in manifest.assets.iter().zip(MEDIA) {
        assert_eq!(
            fs::read(root.join("assets").join(&asset.digest)).unwrap(),
            bytes
        );
    }
}

#[test]
fn restores_unicode_metadata_and_original_media() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("本棚");
    let snapshot = dir.path().join("控え");
    let restored = dir.path().join("復元");
    let mut library = Library::init(&root).unwrap();
    let mut manifest = media();
    manifest.metadata["comment"] = "音声と写真 — किताब".into();
    save(&mut library, &root, &manifest);
    library.backup(&snapshot).unwrap();
    let copy = Library::restore(&snapshot, &restored).unwrap();
    assert_eq!(copy.id().unwrap(), library.id().unwrap());
    assert_eq!(
        copy.read_capture(&manifest.id).unwrap().digest().unwrap(),
        manifest.digest().unwrap()
    );
    check_media(&restored, &manifest);
}

#[test]
fn backup_and_restore_preserve_registered_assets_for_reexport() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("library");
    let snapshot = dir.path().join("snapshot");
    let restored = dir.path().join("restored");
    let export = dir.path().join("export");
    let library = Library::init(&root).unwrap();
    let manifest = media();
    let registered = &manifest.assets[0];
    let loose = &manifest.assets[1];
    let registered_path = Path::new("assets").join(&registered.digest);
    let loose_path = Path::new("assets").join(&loose.digest);
    fs::write(root.join(&registered_path), MEDIA[0]).unwrap();
    fs::write(root.join(&loose_path), MEDIA[1]).unwrap();
    let db = rusqlite::Connection::open(root.join("library.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO assets (digest, size_bytes, media_type) VALUES (?1, ?2, ?3)",
        rusqlite::params![registered.digest, MEDIA[0].len() as i64, "image/png"],
    )
    .unwrap();
    drop(db);

    library.backup(&snapshot).unwrap();
    assert_eq!(fs::read(snapshot.join(&registered_path)).unwrap(), MEDIA[0]);
    assert!(!snapshot.join(&loose_path).exists());

    // Restore must also ignore loose bytes, even when the snapshot contains them.
    fs::write(snapshot.join(&loose_path), MEDIA[1]).unwrap();
    let copy = Library::restore(&snapshot, &restored).unwrap();
    assert_eq!(fs::read(restored.join(&registered_path)).unwrap(), MEDIA[0]);
    assert!(!restored.join(&loose_path).exists());

    copy.export(&export, false).unwrap();
    assert_eq!(fs::read(export.join(registered_path)).unwrap(), MEDIA[0]);
    assert!(!export.join(loose_path).exists());
}

#[test]
fn concurrent_backup_has_all_or_none_of_the_new_capture() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("library");
    let snapshot = dir.path().join("snapshot");
    let library = Library::init(&root).unwrap();
    let mut writer = Library::open(&root).unwrap();
    let manifest = media();
    let begin = Barrier::new(2);
    thread::scope(|scope| {
        let (root, manifest, begin) = (&root, &manifest, &begin);
        scope.spawn(move || {
            begin.wait();
            save(&mut writer, root, manifest);
        });
        begin.wait();
        library.backup(&snapshot).unwrap();
    });
    let restored = dir.path().join("restored");
    let copy = Library::restore(&snapshot, &restored).unwrap();
    let inbox = copy.list_inbox().unwrap();
    if inbox.is_empty() {
        assert_eq!(fs::read_dir(restored.join("assets")).unwrap().count(), 0);
    } else {
        assert_eq!(inbox.len(), 1);
        assert_eq!(inbox[0].id, manifest.id);
        check_media(&restored, &manifest);
    }
    assert_eq!(library.list_inbox().unwrap().len(), 1);
}

#[test]
fn damaged_asset_does_not_publish_a_restored_library() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("library");
    let snapshot = dir.path().join("snapshot");
    let restored = dir.path().join("restored");
    let mut library = Library::init(&root).unwrap();
    let manifest = media();
    save(&mut library, &root, &manifest);
    library.backup(&snapshot).unwrap();
    let mut damaged = MEDIA[0].to_vec();
    damaged[0] ^= 1;
    fs::write(
        snapshot.join("assets").join(&manifest.assets[0].digest),
        damaged,
    )
    .unwrap();
    assert!(Library::restore(&snapshot, &restored).is_err());
    assert!(!restored.exists());
    check_media(&root, &manifest);
}

#[test]
fn changed_capture_metadata_prevents_backup_and_restore() {
    assert_capture_corruption_prevents_publication("UPDATE captures SET metadata = '{}'");
}

#[test]
fn missing_capture_asset_prevents_backup_and_restore() {
    assert_capture_corruption_prevents_publication(
        "DELETE FROM capture_assets WHERE position = (SELECT max(position) FROM capture_assets)",
    );
}

fn assert_capture_corruption_prevents_publication(sql: &str) {
    let dir = tempdir().unwrap();
    let root = dir.path().join("library");
    let snapshot = dir.path().join("snapshot");
    let backup = dir.path().join("backup");
    let restored = dir.path().join("restored");
    let mut library = Library::init(&root).unwrap();
    save(&mut library, &root, &media());
    library.backup(&snapshot).unwrap();

    for path in [&root, &snapshot] {
        let db = rusqlite::Connection::open(path.join("library.sqlite3")).unwrap();
        assert_eq!(db.execute(sql, []).unwrap(), 1);
    }

    assert!(matches!(library.backup(&backup), Err(Error::Corrupt(_))));
    assert!(!backup.exists());
    assert!(matches!(
        Library::restore(&snapshot, &restored),
        Err(Error::Corrupt(_))
    ));
    assert!(!restored.exists());
}

#[test]
fn io_failure_does_not_publish_or_overwrite_a_backup() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("library");
    let snapshot = dir.path().join("snapshot");
    let mut library = Library::init(&root).unwrap();
    let manifest = media();
    save(&mut library, &root, &manifest);
    fs::create_dir(&snapshot).unwrap();
    assert!(library.backup(&snapshot).is_err());
    assert_eq!(fs::read_dir(&snapshot).unwrap().count(), 0);
    fs::remove_dir(&snapshot).unwrap();
    fs::remove_file(root.join("assets").join(&manifest.assets[0].digest)).unwrap();
    assert!(library.backup(&snapshot).is_err());
    assert!(!snapshot.exists());
}

#[test]
fn restore_clears_routing_but_preserves_historical_receipts() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("library");
    let snapshot = dir.path().join("snapshot");
    let dest = dir.path().join("restored");
    let mut library = Library::init(&root).unwrap();
    let manifest = media();
    save(&mut library, &root, &manifest);
    let db = rusqlite::Connection::open(root.join("library.sqlite3")).unwrap();
    let digest = manifest.digest().unwrap();
    let id = library.id().unwrap();
    db.execute(
        "UPDATE outbox SET destination_library = ?1, attempts = 3, next_attempt = 'later', error_code = 'retry'",
        [&id],
    ).unwrap();
    db.execute(
        "INSERT INTO receipts (origin_device, capture_id, destination_library, manifest_digest, committed_sequence) \
         VALUES (?1, ?2, ?3, ?4, 1)",
        [&manifest.origin_device, &manifest.id, &id, &digest],
    ).unwrap();
    drop(db);
    library.backup(&snapshot).unwrap();
    let copy = Library::restore(&snapshot, &dest).unwrap();
    let db = rusqlite::Connection::open(dest.join("library.sqlite3")).unwrap();
    let route = db
        .query_row(
            "SELECT state, destination_library, attempts, next_attempt, error_code FROM outbox",
            [],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(route, ("pending".into(), None, 0, None, None));
    let receipt = db.query_row(
        "SELECT origin_device, capture_id, destination_library, manifest_digest, committed_sequence FROM receipts",
        [],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?,
            row.get::<_, String>(3)?, row.get::<_, i64>(4)?)),
    ).unwrap();
    assert_eq!(
        receipt,
        (manifest.origin_device, manifest.id, id, digest, 1)
    );
    drop(copy);
}

#[test]
fn restored_quoted_thought_replays_only_to_its_original_library() {
    let dir = tempdir().unwrap();
    let desktop_root = dir.path().join("desktop");
    let mut desktop = Library::init(&desktop_root).unwrap();
    let destination = desktop.id().unwrap();
    let other = Library::init(dir.path().join("other"))
        .unwrap()
        .id()
        .unwrap();
    let mut queue = Library::init(dir.path().join("queue")).unwrap();
    let mut mirror = Mirror::open(&dir.path().join("mirror"), &destination).unwrap();
    let note = desktop
        .operate(
            "create",
            json!({"client_id":"desktop","request_id":"note","kind":"note","title":"DNS","text":"old address"}),
        )
        .unwrap();
    let note_id = note["id"].as_str().unwrap();
    let delta = MirrorFeed::default()
        .delta(&desktop, &mirror.inventory().unwrap())
        .unwrap();
    mirror.apply(&delta).unwrap();
    let page = mirror.read_page(note_id, None, 0).unwrap();
    let thought = CaptureManifest::parse(
        &json!({
            "payload_version": 1,
            "id": "01950000-0000-7000-8000-000000000011",
            "origin_device": queue.id().unwrap(),
            "captured_at": "2026-12-30T00:00:00Z",
            "assets": [],
            "metadata": {
                "comment": "Check TTL",
                "passage": {
                    "library_id": destination,
                    "object_id": note_id,
                    "revision_id": page.revision,
                    "anchor": page.passages[0].anchor,
                    "quote": "old address",
                    "locator": "Paragraph 1"
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    queue.save_capture(&thought, &[], "thought").unwrap();
    queue.assign_destination(&thought.id, &destination).unwrap();

    let snapshot = dir.path().join("snapshot");
    queue.backup(&snapshot).unwrap();
    assert!(
        queue
            .claim_transfer(&thought.id, &destination, false)
            .unwrap()
    );
    let receipt = desktop.import_capture(&thought, &[]).unwrap();
    drop(desktop); // The acknowledgment never reached the queue.

    let restored_root = dir.path().join("restored");
    let mut restored = Library::restore(&snapshot, &restored_root).unwrap();
    assert_eq!(
        restored.pending_transfers(0, None).unwrap().ids,
        [thought.id.as_str()]
    );
    // Restore clears routing. The passage itself still restricts both claim paths.
    assert!(!restored.claim_transfer(&thought.id, &other, true).unwrap());
    assert!(matches!(
        restored.assign_destination(&thought.id, &other),
        Err(Error::Conflict(_))
    ));
    assert!(!restored.claim_transfer(&thought.id, &other, false).unwrap());
    assert!(
        restored
            .claim_transfer(&thought.id, &destination, false)
            .unwrap()
    );
    let retry = restored.read_capture(&thought.id).unwrap();
    assert_eq!(retry.metadata["passage"], thought.metadata["passage"]);
    assert_eq!(retry.digest().unwrap(), thought.digest().unwrap());

    let mut desktop = Library::open(&desktop_root).unwrap();
    let replay = desktop.import_capture(&retry, &[]).unwrap();
    assert_eq!(replay, receipt);
    restored.record_receipt(&replay).unwrap();
    assert_eq!(restored.transfer_state(&thought.id).unwrap(), "delivered");
    let inbox = desktop.inbox_page(false, 0).unwrap();
    assert_eq!(inbox.len(), 1);
    assert_eq!(
        inbox[0].passage.as_deref(),
        Some("old address\nDNS · Revision 1 · Paragraph 1")
    );
}

#[test]
fn interrupted_v4_upgrade_preserves_the_pending_original_for_retry() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("library");
    let mut library = Library::init(&root).unwrap();
    let manifest = media();
    save(&mut library, &root, &manifest);
    let digest = manifest.digest().unwrap();
    drop(library);

    let path = root.join("library.sqlite3");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(
        "ALTER TABLE outbox DROP COLUMN frozen;
         PRAGMA user_version = 4;
         ALTER TABLE outbox ADD COLUMN frozen INTEGER NOT NULL DEFAULT 0;",
    )
    .unwrap();
    drop(db);

    assert!(matches!(
        Library::open(&root),
        Err(Error::Sql(error)) if error.to_string().contains("duplicate column name: frozen")
    ));
    let db = Connection::open(&path).unwrap();
    let version: i64 = db
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 4);
    let pending: (String, String, i64) = db
        .query_row(
            "SELECT q.state, c.manifest_digest, q.frozen
             FROM outbox q JOIN captures c ON c.id = q.capture_id WHERE q.capture_id = ?1",
            [&manifest.id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(pending, ("pending".into(), digest.clone(), 0));
    check_media(&root, &manifest);
    db.execute_batch("ALTER TABLE outbox DROP COLUMN frozen;")
        .unwrap();
    drop(db);

    drop(Library::open(&root).unwrap());
    let library = Library::open_read_only(&root).unwrap();
    assert_eq!(
        library.pending_transfers(0, None).unwrap().ids,
        [manifest.id.as_str()]
    );
    assert_eq!(
        library
            .read_capture(&manifest.id)
            .unwrap()
            .digest()
            .unwrap(),
        digest
    );
    check_media(&root, &manifest);
}

#[test]
fn restores_a_v1_snapshot() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("source");
    let dest = dir.path().join("restored");
    let id = "01944160-0000-7000-8000-000000000009";
    fs::create_dir(&source).unwrap();
    drop(common::seed_v1_db(&source.join("library.sqlite3"), id, 0));

    let restored = Library::restore(&source, &dest).unwrap();
    assert_eq!(restored.id().unwrap(), id);
}

#[test]
fn failed_migration_leaves_a_v1_snapshot_unchanged() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("source");
    let dest = dir.path().join("restored");
    fs::create_dir(&source).unwrap();
    let path = source.join("library.sqlite3");
    common::seed_v1_db(&path, "01944160-0000-7000-8000-000000000009", 0)
        .execute_batch("CREATE TABLE assets (collision TEXT)")
        .unwrap();
    let bytes = fs::read(&path).unwrap();
    assert!(Library::restore(&source, &dest).is_err());
    assert!(!dest.exists());
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[cfg(unix)]
#[test]
fn rejects_snapshot_asset_symlink_even_with_correct_bytes() {
    use std::os::unix::fs::symlink;

    let dir = tempdir().unwrap();
    let root = dir.path().join("library");
    let snapshot = dir.path().join("snapshot");
    let dest = dir.path().join("restored");
    let mut library = Library::init(&root).unwrap();
    let manifest = media();
    save(&mut library, &root, &manifest);
    library.backup(&snapshot).unwrap();
    let relative = Path::new("assets").join(&manifest.assets[0].digest);
    fs::remove_file(snapshot.join(&relative)).unwrap();
    symlink(root.join(&relative), snapshot.join(relative)).unwrap();
    assert!(Library::restore(&snapshot, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn future_schema_leaves_destination_absent() {
    let dir = tempdir().unwrap();
    let source = Library::init(dir.path().join("source")).unwrap();
    let snapshot = dir.path().join("snapshot");
    let dest = dir.path().join("dest");
    source.backup(&snapshot).unwrap();
    let db = rusqlite::Connection::open(snapshot.join("library.sqlite3")).unwrap();
    db.pragma_update(None, "user_version", 999).unwrap();
    drop(db);
    assert!(matches!(
        Library::restore(&snapshot, &dest),
        Err(kernel::Error::Unsupported(_))
    ));
    assert!(!dest.exists());
}
