use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};

use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use uuid::Uuid;

use crate::{Error, Result};

const DB_NAME: &str = "library.sqlite3";
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_library.sql"),
    include_str!("../migrations/0002_capture.sql"),
    include_str!("../migrations/0003_knowledge.sql"),
    include_str!("../migrations/0004_recall.sql"),
    include_str!("../migrations/0005_capture_freeze.sql"),
];
pub(crate) const LATEST: usize = MIGRATIONS.len();

pub struct Library {
    pub(crate) conn: Connection,
    pub(crate) root: PathBuf,
}

impl Library {
    pub fn init(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        reject_root_symlink(path)?;
        private_directory(path, true)?;
        let root = path.canonicalize()?;
        if root.read_dir()?.next().transpose()?.is_some() {
            return Err(Error::Conflict("library destination is not empty".into()));
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(root.join(DB_NAME)) {
            Ok(file) => drop(file),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                return Err(Error::Conflict("library database already exists".into()));
            }
            Err(error) => return Err(error.into()),
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
        }
        private_directory(&root.join("assets"), false)?;
        private_directory(&root.join("staging"), false)?;

        let mut conn = connect(&root, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        configure(&conn)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Exclusive)?;
        apply_migrations(&tx, 0)?;
        tx.execute(
            "INSERT INTO library (id, seq) VALUES (?1, 0)",
            [Uuid::now_v7().to_string()],
        )?;
        tx.execute_batch(
            "CREATE VIRTUAL TABLE temp.fts_probe USING fts5(content);
             DROP TABLE temp.fts_probe;",
        )?;
        verify_database(&tx)?;
        tx.commit()?;
        Ok(Self { conn, root })
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        reject_root_symlink(path)?;
        let root = path.canonicalize().map_err(missing_library)?;
        let conn = connect(&root, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let version = existing_version(&conn)?;
        let library = Self { conn, root };
        library.id()?;
        configure(&library.conn)?;
        if version < LATEST {
            library.upgrade()?;
        }
        Ok(library)
    }

    pub fn open_read_only(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        reject_root_symlink(path)?;
        let root = path.canonicalize().map_err(missing_library)?;
        let conn = connect(&root, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let version = existing_version(&conn)?;
        if version != LATEST {
            return Err(Error::Unsupported(format!(
                "schema {version} must be upgraded before read-only access"
            )));
        }
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "query_only", true)?;
        let library = Self { conn, root };
        library.id()?;
        Ok(library)
    }

    pub fn id(&self) -> Result<String> {
        self.conn
            .query_row("SELECT id FROM library", [], |row| row.get(0))
            .optional()?
            .ok_or_else(|| Error::Corrupt("library identity is missing".into()))
    }

    fn upgrade(&self) -> Result<()> {
        // Keep the SQLite writer lock throughout snapshot and migration. In WAL
        // mode the other connection can back up the committed schema under that lock.
        let mut writer = connect(&self.root, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        configure(&writer)?;
        let tx = writer.transaction_with_behavior(TransactionBehavior::Exclusive)?;
        let version = existing_version(&tx)?;
        if version == LATEST {
            return Ok(());
        }
        let name = self.root.file_name().ok_or_else(|| {
            Error::Invalid("library root has no name for a sibling backup".into())
        })?;
        let mut snapshot = name.to_os_string();
        snapshot.push(format!(".pre-v{LATEST}-{}", Uuid::now_v7()));
        self.backup(self.root.with_file_name(snapshot))?;
        apply_migrations(&tx, version)?;
        verify_database(&tx)?;
        tx.commit()?;
        Ok(())
    }
}

fn reject_root_symlink(path: &Path) -> Result<()> {
    // Ignore trailing separators and `.` so they cannot hide a final symlink.
    // Parent components still resolve normally (e.g. /var on macOS).
    match fs::symlink_metadata(path.components().as_path()) {
        Ok(metadata) if metadata.is_symlink() => {
            Err(Error::Invalid("library root must not be a symlink".into()))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn private_directory(path: &Path, recursive: bool) -> std::io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(recursive);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

fn missing_library(error: std::io::Error) -> Error {
    if error.kind() == ErrorKind::NotFound {
        Error::NotFound("library database does not exist".into())
    } else {
        error.into()
    }
}

fn connect(root: &Path, flags: OpenFlags) -> Result<Connection> {
    let path = root.join(DB_NAME);
    if !fs::symlink_metadata(&path)
        .map_err(missing_library)?
        .is_file()
    {
        return Err(Error::Corrupt(
            "library database is not a regular file".into(),
        ));
    }
    let conn = Connection::open_with_flags(path, flags)?;
    conn.busy_timeout(Duration::from_secs(2))?;
    conn.execute_batch(
        "CREATE TEMP VIEW offline_revision_assets AS SELECT * FROM main.revision_assets",
    )?;
    Ok(conn)
}

pub(crate) fn configure(conn: &Connection) -> Result<()> {
    conn.pragma_update(None, "foreign_keys", true)?;
    let mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
    if mode != "wal" {
        return Err(Error::Unsupported(
            "library storage does not support WAL".into(),
        ));
    }
    conn.pragma_update(None, "synchronous", "FULL")?;
    Ok(())
}

fn existing_version(conn: &Connection) -> Result<usize> {
    let version: i32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    match usize::try_from(version) {
        Ok(version) if (1..=LATEST).contains(&version) => Ok(version),
        Ok(version) if version > LATEST => Err(Error::Unsupported(format!(
            "unsupported library schema {version}"
        ))),
        _ => Err(Error::Corrupt("library has no valid schema version".into())),
    }
}

pub(crate) fn apply_migrations(conn: &Connection, from: usize) -> Result<()> {
    for (index, migration) in MIGRATIONS.iter().enumerate().skip(from) {
        conn.execute_batch(migration)?;
        if index + 1 == 4 {
            crate::interchange::reindex(conn)?;
        }
        conn.pragma_update(None, "user_version", (index + 1) as i32)?;
    }
    Ok(())
}

fn verify_database(conn: &Connection) -> Result<()> {
    let integrity: String = conn.pragma_query_value(None, "integrity_check", |row| row.get(0))?;
    let bad_reference = conn
        .query_row("PRAGMA foreign_key_check", [], |_| Ok(()))
        .optional()?;
    if integrity != "ok" || bad_reference.is_some() {
        return Err(Error::Corrupt(
            "library failed migration integrity checks".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_open_does_not_allow_writes() {
        let dir = tempfile::tempdir().unwrap();
        let writable = Library::init(dir.path()).unwrap();
        let library = Library::open_read_only(dir.path()).unwrap();
        assert_eq!(writable.id().unwrap(), library.id().unwrap());
        assert!(
            library
                .conn
                .execute("UPDATE library SET seq = 1", [])
                .is_err()
        );
    }

    #[test]
    fn every_library_connection_enforces_foreign_keys_and_can_search_fts5() {
        let dir = tempfile::tempdir().unwrap();
        let first = Library::init(dir.path()).unwrap();
        let second = Library::open(dir.path()).unwrap();
        for library in [first, second] {
            let conn = &library.conn;
            conn.execute_batch(
                "CREATE TEMP TABLE parent(id INTEGER PRIMARY KEY);
                 CREATE TEMP TABLE child(parent INTEGER REFERENCES parent(id));
                 CREATE VIRTUAL TABLE temp.probe USING fts5(content);
                 INSERT INTO probe VALUES ('old address');",
            )
            .unwrap();
            assert!(conn.execute("INSERT INTO child VALUES (1)", []).is_err());
            assert_eq!(
                conn.query_row(
                    "SELECT content FROM probe WHERE probe MATCH 'address'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .unwrap(),
                "old address"
            );
            assert_eq!(
                conn.pragma_query_value(None, "journal_mode", |row| row.get::<_, String>(0))
                    .unwrap(),
                "wal"
            );
            assert_eq!(
                conn.pragma_query_value(None, "synchronous", |row| row.get::<_, i32>(0))
                    .unwrap(),
                2
            );
        }
    }
}
