use kernel::{CaptureManifest, Error, Library};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, sync::Barrier, thread};

fn text() -> CaptureManifest {
    CaptureManifest::parse(include_str!("../../../fixtures/capture-v1.json")).unwrap()
}

fn media() -> (CaptureManifest, Vec<PathBuf>) {
    let manifest =
        CaptureManifest::parse(include_str!("../../../fixtures/capture-media-v1.json")).unwrap();
    let paths = ["photo.png", "audio.wav"].map(|name| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/media")
            .join(name)
    });
    (manifest, paths.into())
}

#[test]
fn media_and_pending_work_survive_restart_without_the_original_paths() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let mut lib = Library::init(&root).unwrap();
    let (manifest, paths) = media();
    let result = lib.save_capture(&manifest, &paths, "save").unwrap();
    drop(lib);

    let mut lib = Library::open(&root).unwrap();
    let replay = lib.save_capture(&manifest, &[], "save").unwrap();
    assert_eq!(
        (replay.id, replay.version),
        (manifest.id.clone(), result.version)
    );
    let mut changed = manifest.clone();
    changed.metadata["comment"] = "different".into();
    assert!(matches!(
        lib.save_capture(&changed, &[], "save"),
        Err(Error::Conflict(_))
    ));
    assert_eq!(
        lib.pending_transfers(0, None).unwrap().ids,
        std::slice::from_ref(&manifest.id)
    );
    let inbox = lib.list_inbox().unwrap();
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0].digest().unwrap(), manifest.digest().unwrap());
    for asset in &inbox[0].assets {
        let bytes = fs::read(root.join("assets").join(&asset.digest)).unwrap();
        assert_eq!(hex::encode(Sha256::digest(bytes)), asset.digest);
    }
    let mut second = manifest.clone();
    second.id = uuid::Uuid::now_v7().to_string();
    lib.save_capture(&second, &paths, "another capture")
        .unwrap();
    let ids: Vec<_> = lib
        .list_inbox()
        .unwrap()
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(ids, [manifest.id, second.id]);
    assert_eq!(fs::read_dir(root.join("assets")).unwrap().count(), 2);
}

#[test]
fn interrupted_save_never_publishes_a_partial_capture() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let mut lib = Library::init(&root).unwrap();
    let (manifest, paths) = media();
    let missing = [dir.path().join("missing"), paths[1].clone()];
    assert!(lib.save_capture(&manifest, &missing, "save").is_err());
    assert!(
        !root
            .join("assets")
            .join(&manifest.assets[0].digest)
            .exists()
    );

    let db = Connection::open(root.join("library.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER interrupt_save BEFORE INSERT ON outbox
        BEGIN SELECT RAISE(ABORT, 'simulated failure before commit'); END;",
    )
    .unwrap();
    assert!(lib.save_capture(&manifest, &paths, "save").is_err());
    assert!(
        root.join("assets")
            .join(&manifest.assets[0].digest)
            .exists()
    );
    drop(lib);
    let mut lib = Library::open(&root).unwrap();
    assert!(lib.list_inbox().unwrap().is_empty());
    assert!(lib.pending_transfers(0, None).unwrap().ids.is_empty());
    assert!(matches!(
        lib.read_capture(&manifest.id),
        Err(Error::NotFound(_))
    ));
    for table in ["actors", "assets", "changes", "requests", "revisions"] {
        let count: i64 = db
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0, "partial write in {table}");
    }
    db.execute_batch("DROP TRIGGER interrupt_save").unwrap();
    lib.save_capture(&manifest, &paths, "save").unwrap();
    assert_eq!(lib.pending_transfers(0, None).unwrap().ids, [manifest.id]);
}

#[test]
fn concurrent_filing_has_one_winner_and_replays_before_version_check() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let mut lib = Library::init(&root).unwrap();
    let manifest = text();
    lib.save_capture(&manifest, &[], "save").unwrap();
    let barrier = Barrier::new(2);
    let (first, second) = thread::scope(|scope| {
        let file = |request_id| {
            let mut writer = Library::open(&root).unwrap();
            barrier.wait();
            writer.file_capture(&manifest.id, 1, request_id)
        };
        let first = scope.spawn(move || file("first"));
        let second = file("second");
        (first.join().unwrap(), second)
    });
    let request = match (first, second) {
        (Ok(result), Err(Error::Conflict(_))) => {
            assert_eq!(result.version, 2);
            "first"
        }
        (Err(Error::Conflict(_)), Ok(result)) => {
            assert_eq!(result.version, 2);
            "second"
        }
        outcome => panic!("unexpected filing results: {outcome:?}"),
    };
    assert_eq!(
        lib.file_capture(&manifest.id, 1, request).unwrap().version,
        2
    );
    assert!(matches!(
        lib.file_capture(&manifest.id, 2, request),
        Err(Error::Conflict(_))
    ));
    assert!(lib.list_inbox().unwrap().is_empty());
    assert_eq!(
        lib.read_capture(&manifest.id).unwrap().digest().unwrap(),
        manifest.digest().unwrap()
    );
    assert_eq!(
        lib.pending_transfers(0, None).unwrap().ids,
        std::slice::from_ref(&manifest.id)
    );
    let db = Connection::open(root.join("library.sqlite3")).unwrap();
    let history: Vec<(String, String, Option<i64>, i64)> = db
        .prepare(
            "SELECT ch.operation, a.id, ch.old_version, ch.new_version
         FROM changes ch JOIN actors a ON a.id = ch.actor WHERE ch.object_id = ?1 ORDER BY ch.seq",
        )
        .unwrap()
        .query_map([&manifest.id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        history,
        [
            ("save_capture".into(), manifest.origin_device, None, 1),
            ("file_capture".into(), lib.id().unwrap(), Some(1), 2),
        ]
    );
}

#[test]
fn only_matching_assigned_receipt_delivers_and_replay_does_not_refile() {
    let dir = tempfile::tempdir().unwrap();
    let mut phone = Library::init(dir.path().join("phone")).unwrap();
    let mut desktop = Library::init(dir.path().join("desktop")).unwrap();
    let manifest = text();
    phone.save_capture(&manifest, &[], "save").unwrap();
    let db = Connection::open(dir.path().join("desktop/library.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER interrupt_import BEFORE INSERT ON receipts
        BEGIN SELECT RAISE(ABORT, 'simulated receiver commit failure'); END;",
    )
    .unwrap();
    assert!(desktop.import_capture(&manifest, &[]).is_err());
    assert!(desktop.list_inbox().unwrap().is_empty());
    db.execute_batch("DROP TRIGGER interrupt_import").unwrap();
    let receipt = desktop.import_capture(&manifest, &[]).unwrap();
    assert_eq!(receipt.origin_device, manifest.origin_device);
    assert_eq!(receipt.capture_id, manifest.id);
    assert_eq!(receipt.manifest_digest, manifest.digest().unwrap());
    assert_eq!(receipt.destination_library, desktop.id().unwrap());
    assert_eq!(receipt.committed_sequence, 1);
    assert!(desktop.pending_transfers(0, None).unwrap().ids.is_empty());
    assert!(phone.record_receipt(&receipt).is_err());
    phone
        .assign_destination(&manifest.id, &receipt.destination_library)
        .unwrap();
    for bad in [
        kernel::Receipt {
            origin_device: uuid::Uuid::now_v7().to_string(),
            ..receipt.clone()
        },
        kernel::Receipt {
            destination_library: uuid::Uuid::now_v7().to_string(),
            ..receipt.clone()
        },
        kernel::Receipt {
            capture_id: uuid::Uuid::now_v7().to_string(),
            ..receipt.clone()
        },
        kernel::Receipt {
            manifest_digest: "0".repeat(64),
            ..receipt.clone()
        },
        kernel::Receipt {
            committed_sequence: 0,
            ..receipt.clone()
        },
    ] {
        assert!(phone.record_receipt(&bad).is_err());
    }
    assert_eq!(
        phone.pending_transfers(0, None).unwrap().ids,
        std::slice::from_ref(&manifest.id)
    );
    phone.record_receipt(&receipt).unwrap();
    phone.record_receipt(&receipt).unwrap();
    assert!(phone.pending_transfers(0, None).unwrap().ids.is_empty());
    let wrong_sequence = kernel::Receipt {
        committed_sequence: receipt.committed_sequence + 1,
        ..receipt.clone()
    };
    assert!(matches!(
        phone.record_receipt(&wrong_sequence),
        Err(Error::Conflict(_))
    ));
    desktop.file_capture(&manifest.id, 1, "file").unwrap();
    assert_eq!(desktop.import_capture(&manifest, &[]).unwrap(), receipt);
    assert!(desktop.list_inbox().unwrap().is_empty());
    let mut changed = manifest.clone();
    changed.metadata["comment"] = "changed".into();
    assert!(matches!(
        desktop.import_capture(&changed, &[]),
        Err(Error::Conflict(_))
    ));
}
