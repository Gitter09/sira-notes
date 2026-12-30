use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use rusqlite::{Connection, backup::Backup};

use crate::{Error, Library, Result, assets, store::LATEST};

const DATABASE: &str = "library.sqlite3";

#[cfg(test)]
std::thread_local! {
    static FAIL_DESTINATION_WRITE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Library {
    pub fn backup(&self, dest: impl AsRef<Path>) -> Result<()> {
        let (temp, image, dest) = stage(dest.as_ref())?;
        let mut target = Connection::open(image.join(DATABASE))?;
        {
            let source = self.conn.unchecked_transaction()?;
            // Fix the WAL read snapshot across all backup steps, even if a writer commits.
            source.query_row("SELECT id FROM library", [], |_| Ok(()))?;
            Backup::new(&source, &mut target)?.run_to_completion(
                128,
                Duration::from_millis(10),
                None,
            )?;
            source.rollback()?;
        }
        let mode: String =
            target.query_row("PRAGMA journal_mode = DELETE", [], |row| row.get(0))?;
        if mode != "delete" {
            return Err(Error::Corrupt("backup database is not standalone".into()));
        }
        let version = verify(&target)?;
        // A committed asset is immutable and this schema has no asset collection.
        copy_assets(&target, version, &self.root, &image)?;
        drop(target);
        publish(temp, &image, &dest)
    }

    pub fn restore(snapshot: impl AsRef<Path>, dest: impl AsRef<Path>) -> Result<Self> {
        let snapshot = snapshot.as_ref();
        assets::require_dir(snapshot)?;
        // An operational snapshot is standalone, never the main file of a live WAL database.
        for sidecar in [
            "library.sqlite3-wal",
            "library.sqlite3-shm",
            "library.sqlite3-journal",
        ] {
            match fs::symlink_metadata(snapshot.join(sidecar)) {
                Ok(_) => {
                    return Err(Error::Corrupt(
                        "snapshot has a SQLite journal sidecar".into(),
                    ));
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => (),
                Err(err) => return Err(err.into()),
            }
        }
        let (temp, image, dest) = stage(dest.as_ref())?;
        io::copy(
            &mut assets::open_regular(&snapshot.join(DATABASE))?,
            &mut File::create_new(image.join(DATABASE))?,
        )?;
        let db = Connection::open(image.join(DATABASE))?;
        db.pragma_update(None, "trusted_schema", "OFF")?;
        let version = verify(&db)?;
        copy_assets(&db, version, snapshot, &image)?;
        if version >= 5 {
            // The live phone may have offered a capture after this snapshot was taken.
            db.execute("UPDATE outbox SET frozen = 1 WHERE frozen = 0", [])?;
        }
        if version >= 2 {
            db.execute(
                "UPDATE outbox SET destination_library = NULL, attempts = 0, next_attempt = NULL, error_code = NULL \
                 WHERE destination_library IS NOT NULL OR attempts <> 0 OR next_attempt IS NOT NULL OR error_code IS NOT NULL",
                [],
            )?;
            verify(&db)?;
        }
        drop(db);
        // Open and migrate older snapshots in staging before making the library visible.
        drop(Self::open(&image)?);
        publish(temp, &image, &dest)?;
        Self::open(dest)
    }
}

pub(crate) fn verify(db: &Connection) -> Result<i64> {
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if !(1..=LATEST as i64).contains(&version) {
        return Err(Error::Unsupported(format!("unsupported schema {version}")));
    }
    if db.pragma_query_value(None, "integrity_check", |r| r.get::<_, String>(0))? != "ok"
        || db.prepare("PRAGMA foreign_key_check")?.exists([])?
    {
        return Err(Error::Corrupt(
            "SQLite integrity or foreign-key check failed".into(),
        ));
    }
    let rows: i64 = db.query_row("SELECT count(*) FROM library", [], |r| r.get(0))?;
    if rows != 1 {
        return Err(Error::Corrupt("invalid library identity row".into()));
    }
    if version >= 2 {
        let mut statement = db.prepare(
            "SELECT id, origin_device, captured_at, payload_version, metadata, manifest_digest \
             FROM captures",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let manifest = crate::outbox::read_manifest(db, row)?;
            let digest = manifest
                .digest()
                .map_err(|err| Error::Corrupt(format!("invalid stored capture manifest: {err}")))?;
            if digest != row.get::<_, String>(5)? {
                return Err(Error::Corrupt(format!(
                    "capture {} manifest digest mismatch",
                    manifest.id
                )));
            }
        }
    }
    Ok(version)
}

fn copy_assets(db: &Connection, version: i64, source: &Path, image: &Path) -> Result<()> {
    if version >= 2 {
        let directory = source.join("assets");
        assets::require_dir(&directory)?;
        let mut statement = db.prepare("SELECT digest, size_bytes FROM assets")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let digest: String = row.get(0)?;
            assets::check_digest(&digest)?;
            assets::install_verified(image, &directory.join(&digest), &digest, row.get(1)?)?;
        }
    }
    Ok(())
}

pub(crate) fn stage(dest: &Path) -> Result<(tempfile::TempDir, PathBuf, PathBuf)> {
    let name = dest
        .file_name()
        .ok_or_else(|| Error::Invalid("destination needs a directory name".into()))?;
    let parent = match dest.parent() {
        Some(path) if !path.as_os_str().is_empty() => path,
        _ => Path::new("."),
    };
    let dest = parent.join(name);
    match fs::symlink_metadata(&dest) {
        Ok(_) => {
            return Err(Error::Conflict(
                "snapshot destination already exists".into(),
            ));
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => (),
        Err(err) => return Err(err.into()),
    }
    let temp = tempfile::tempdir_in(parent)?;
    let image = temp.path().join("image");
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&image)?;
    builder.create(image.join("assets"))?;
    builder.create(image.join("staging"))?;
    Ok((temp, image, dest))
}

pub(crate) fn publish(_temp: tempfile::TempDir, image: &Path, dest: &Path) -> Result<()> {
    let database = File::open(image.join(DATABASE))?;
    #[cfg(test)]
    if FAIL_DESTINATION_WRITE.replace(false) {
        return Err(io::Error::from(io::ErrorKind::StorageFull).into());
    }
    database.sync_all()?;
    drop(database);
    assets::sync_dir(&image.join("assets"))?;
    assets::sync_dir(image)?;
    rename_noreplace(image, dest)?;
    assets::sync_dir(dest.parent().expect("staged destination has a parent"))
}

#[cfg(any(target_os = "linux", target_os = "android", target_os = "macos"))]
pub(crate) fn rename_noreplace(source: &Path, dest: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};

    let source = CString::new(source.as_os_str().as_bytes())?;
    let dest = CString::new(dest.as_os_str().as_bytes())?;
    // Both C paths are live through the call; exclusive rename never replaces an existing entry.
    let status = unsafe {
        #[cfg(target_os = "macos")]
        {
            libc::renameatx_np(
                libc::AT_FDCWD,
                source.as_ptr(),
                libc::AT_FDCWD,
                dest.as_ptr(),
                libc::RENAME_EXCL,
            )
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            libc::syscall(
                libc::SYS_renameat2,
                libc::AT_FDCWD,
                source.as_ptr(),
                libc::AT_FDCWD,
                dest.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        }
    };
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn rename_noreplace(source: &Path, dest: &Path) -> io::Result<()> {
    // std::fs::rename on Windows cannot replace an existing directory.
    fs::rename(source, dest)
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "windows"
)))]
pub(crate) fn rename_noreplace(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "exclusive directory rename unavailable",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_copies_assets_referenced_only_by_a_historical_revision() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        let snapshot = dir.path().join("snapshot");
        let restored = dir.path().join("restored");
        let library = Library::init(&root).unwrap();
        let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        fs::write(root.join("assets").join(digest), b"abc").unwrap();
        library
            .conn
            .execute_batch(
                "BEGIN;
             INSERT INTO actors (id, kind, display_label) VALUES ('author', 'human', 'Author');
             INSERT INTO objects VALUES ('source', 'source', 'r2', 2, 1, NULL, 0);
             INSERT INTO revisions VALUES
                 ('r1', 'source', 1, 1, 'author', NULL, 'text', NULL, '{}'),
                 ('r2', 'source', 2, 2, 'author', NULL, 'text', NULL, '{}');
             INSERT INTO changes VALUES
                 (1, 'author', '2026-12-27T00:00:00Z', 'create', 'source', NULL, 1),
                 (2, 'author', '2026-12-27T00:00:00Z', 'update', 'source', 1, 2);
             UPDATE library SET seq = 2;
             COMMIT;",
            )
            .unwrap();
        library
            .conn
            .execute("INSERT INTO assets VALUES (?1, 3, 'text/plain')", [digest])
            .unwrap();
        library
            .conn
            .execute("INSERT INTO revision_assets VALUES ('r1', ?1)", [digest])
            .unwrap();

        library.backup(&snapshot).unwrap();
        drop(Library::restore(&snapshot, &restored).unwrap());
        assert_eq!(
            fs::read(restored.join("assets").join(digest)).unwrap(),
            b"abc".as_slice()
        );
    }

    #[test]
    fn storage_full_leaves_no_partial_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("library");
        let dest = dir.path().join("snapshot");
        let library = Library::init(&root).unwrap();

        FAIL_DESTINATION_WRITE.set(true);
        assert!(matches!(
            library.backup(&dest),
            Err(Error::Io(err)) if err.kind() == io::ErrorKind::StorageFull
        ));
        assert!(!dest.exists());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
