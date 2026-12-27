mod common;

use std::fs;

use kernel::{Error, Library};
use rusqlite::Connection;
use tempfile::tempdir;
use uuid::{Uuid, Version};

#[test]
fn open_does_not_initialize_missing_stores() {
    let dir = tempdir().unwrap();
    let missing = dir.path().join("missing");
    assert!(Library::open(&missing).is_err());
    assert!(!missing.exists());
    assert!(Library::open(dir.path()).is_err());
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
}

#[test]
fn initializes_empty_destination_without_replacing_existing_library() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("図書館");
    fs::create_dir(&root).unwrap();
    let lib = Library::init(&root).unwrap();
    let id = lib.id().unwrap();
    assert_eq!(
        Uuid::parse_str(&id).unwrap().get_version(),
        Some(Version::SortRand)
    );
    assert!(root.join("assets").is_dir());
    assert!(root.join("staging").is_dir());
    assert!(matches!(Library::init(&root), Err(Error::Conflict(_))));
    drop(lib);
    assert_eq!(Library::open(&root).unwrap().id().unwrap(), id);
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn init_rejects_root_symlink_without_touching_target() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let dir = tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o755)).unwrap();
    let link = dir.path().join("link");
    symlink(&target, &link).unwrap();

    for root in [link.join("."), link] {
        let result = Library::init(root);
        assert_eq!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o755
        );
        assert_eq!(target.read_dir().unwrap().count(), 0);
        assert!(matches!(result, Err(Error::Invalid(_))));
    }
}

#[cfg(unix)]
#[test]
fn open_rejects_root_symlink() {
    use std::os::unix::fs::symlink;

    let dir = tempdir().unwrap();
    let target = dir.path().join("target");
    drop(Library::init(&target).unwrap());
    let link = dir.path().join("link");
    symlink(&target, &link).unwrap();

    assert!(matches!(Library::open(&link), Err(Error::Invalid(_))));
}

#[cfg(unix)]
#[test]
fn library_accepts_symlink_in_parent_path() {
    use std::os::unix::fs::symlink;

    let dir = tempdir().unwrap();
    let parent = dir.path().join("parent");
    fs::create_dir(&parent).unwrap();
    let alias = dir.path().join("alias");
    symlink(&parent, &alias).unwrap();

    let root = alias.join("library");
    let library = Library::init(&root).unwrap();
    let id = library.id().unwrap();
    drop(library);
    assert_eq!(Library::open(&root).unwrap().id().unwrap(), id);
}

#[test]
fn rejects_future_schema_without_modifying_database() {
    let root = tempdir().unwrap();
    let db = root.path().join("library.sqlite3");
    Connection::open(&db)
        .unwrap()
        .execute_batch("PRAGMA user_version = 99;")
        .unwrap();
    let before = fs::read(&db).unwrap();
    assert!(matches!(
        Library::open(root.path()),
        Err(Error::Unsupported(_))
    ));
    assert_eq!(fs::read(db).unwrap(), before);
    assert_eq!(root.path().read_dir().unwrap().count(), 1);
}

fn v1_library(root: &std::path::Path, extra_sql: &str) -> String {
    fs::create_dir(root).unwrap();
    fs::create_dir(root.join("assets")).unwrap();
    fs::create_dir(root.join("staging")).unwrap();
    let id = Uuid::now_v7().to_string();
    common::seed_v1_db(&root.join("library.sqlite3"), &id, 17)
        .execute_batch(extra_sql)
        .unwrap();
    id
}

fn version(conn: &Connection) -> i32 {
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap()
}

#[test]
fn upgrade_keeps_verified_old_snapshot_in_sibling() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("library");
    let id = v1_library(&root, "");
    assert_eq!(Library::open(&root).unwrap().id().unwrap(), id);
    let upgraded = Connection::open(root.join("library.sqlite3")).unwrap();
    assert_eq!(version(&upgraded), 4);
    let sibling = dir
        .path()
        .read_dir()
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|entry| entry != &root)
        .unwrap();
    let snapshot = Connection::open(sibling.join("library.sqlite3")).unwrap();
    assert_eq!(version(&snapshot), 1);
    assert_eq!(
        snapshot
            .query_row("SELECT id, seq FROM library", [], |row| Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
            )))
            .unwrap(),
        (id, 17)
    );
}

#[test]
fn v2_upgrade_and_snapshot_restore_preserve_search() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("library");
    let id = v1_library(&root, include_str!("../migrations/0002_capture.sql"));
    let db = Connection::open(root.join("library.sqlite3")).unwrap();
    db.execute_batch(
        "PRAGMA user_version = 2;
         INSERT INTO actors (id, kind, display_label) VALUES ('author', 'human', 'Author');
         BEGIN;
         INSERT INTO objects VALUES ('note', 'note', 'revision', 1, 17, NULL, 0);
         INSERT INTO revisions VALUES ('revision', 'note', 1, 17, 'author', NULL, 'text', 'needle', '{}');
         INSERT INTO changes VALUES (17, 'author', '2026-12-27T00:00:00Z', 'create', 'note', NULL, 1);
         INSERT INTO search_fts (object_id, body) VALUES ('note', 'needle');
         COMMIT;",
    )
    .unwrap();
    drop(db);

    assert!(matches!(
        Library::open_read_only(&root),
        Err(Error::Unsupported(_))
    ));
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    drop(Library::open(&root).unwrap());
    let snapshot = dir
        .path()
        .read_dir()
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|entry| {
            entry
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("library.pre-v4-")
        })
        .unwrap();
    let snapshot_db = Connection::open(snapshot.join("library.sqlite3")).unwrap();
    assert_eq!(version(&snapshot_db), 2);
    drop(snapshot_db);

    let restored = dir.path().join("restored");
    assert_eq!(
        Library::restore(&snapshot, &restored)
            .unwrap()
            .id()
            .unwrap(),
        id
    );
    for path in [root, restored] {
        let db = Connection::open(path.join("library.sqlite3")).unwrap();
        assert_eq!(version(&db), 4);
        assert_eq!(
            db.query_row(
                "SELECT object_id FROM search_fts WHERE search_fts MATCH 'needle'",
                [],
                |row| row.get::<_, String>(0),
            )
            .unwrap(),
            "note"
        );
    }
}

#[test]
fn failed_migration_rolls_back_statements_and_schema_version() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("library");
    let id = v1_library(
        &root,
        "CREATE TABLE outbox (legacy TEXT); INSERT INTO outbox VALUES ('preserve');",
    );
    assert!(Library::open(&root).is_err());
    assert_eq!(dir.path().read_dir().unwrap().count(), 2);
    let conn = Connection::open(root.join("library.sqlite3")).unwrap();
    assert_eq!(version(&conn), 1);
    assert_eq!(
        conn.query_row("SELECT id FROM library", [], |row| row.get::<_, String>(0))
            .unwrap(),
        id
    );
    assert_eq!(
        conn.query_row("SELECT legacy FROM outbox", [], |row| row
            .get::<_, String>(0))
            .unwrap(),
        "preserve"
    );
    assert_eq!(
        conn.query_row(
            "SELECT count(*) FROM sqlite_schema WHERE type = 'table'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap(),
        2
    );
}
