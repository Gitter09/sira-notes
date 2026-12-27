use std::path::Path;

use rusqlite::{Connection, params};

pub(super) fn seed_v1_db(path: &Path, id: &str, seq: i64) -> Connection {
    let db = Connection::open(path).unwrap();
    db.execute_batch(include_str!("../../migrations/0001_library.sql"))
        .unwrap();
    db.pragma_update(None, "user_version", 1).unwrap();
    db.execute(
        "INSERT INTO library (id, seq) VALUES (?1, ?2)",
        params![id, seq],
    )
    .unwrap();
    db
}
