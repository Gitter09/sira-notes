//! Only plain document edits can use this path. Structure, visibility and aliases
//! stay fixed; each touched object advances and all other rows are append-only.
use super::*;
use rusqlite::params;

pub(super) const FORMAT: u32 = 2;
const OBJECTS: usize = 1;
pub(super) const MAX_EDITS: i64 = 256;
// Materialize the sequence range first. Otherwise SQLite can group by scanning
// the entire (object_id, seq) index even for a single edit.
const WINDOW: &str = "WITH recent AS MATERIALIZED (SELECT object_id,old_version FROM change_items WHERE seq>?1),
    touched AS (SELECT object_id,min(old_version) AS previous FROM recent GROUP BY object_id),
    fresh AS (SELECT r.id FROM change_items i JOIN revisions r ON r.object_id=i.object_id AND r.version=i.new_version WHERE i.seq>?1),
    masked AS (SELECT id FROM objects WHERE id IN (SELECT object_id FROM touched) AND trash_sequence IS NOT NULL)";

// Bind the complete transition to its verified predecessor, including order and
// sequence. A v1 inventory still independently describes the resulting snapshot.
fn target(d: &Delta) -> Result<String> {
    // Stream the same JSON bytes without buffering the entire edit batch.
    struct HashWriter(Sha256);
    impl std::io::Write for HashWriter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.update(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let mut hash = HashWriter(Sha256::new());
    serde_json::to_writer(
        &mut hash,
        &(d.format, &d.library, d.sequence, &d.base, &d.remove, &d.add),
    )?;
    Ok(hex::encode(hash.0.finalize()))
}

pub(super) fn project(
    db: &Connection,
    inv: &Inventory,
    base: &str,
    sequence: i64,
) -> Result<Option<Delta>> {
    let count: i64 = db.query_row(
        "SELECT count(*) FROM changes WHERE seq>? AND operation='edit'",
        [inv.sequence],
        |r| r.get(0),
    )?;
    if count != sequence - inv.sequence {
        return Ok(None);
    }
    let mut patch = Delta {
        format: FORMAT,
        library: inv.library.clone(),
        sequence,
        base: base.to_owned(),
        target: String::new(),
        remove: vec![],
        add: vec![],
    };
    // Reconstruct only the prior object headers. Requiring their unmasked hashes
    // in the authorized base also excludes hidden descendants and private endpoints.
    let mut previous = db.prepare(&format!("{WINDOW} SELECT json_array(o.id,o.kind,r.id,t.previous,o.created_sequence,NULL,o.inbox)
        FROM touched t JOIN objects o ON o.id=t.object_id JOIN revisions r ON r.object_id=o.id AND r.version=t.previous
        WHERE o.trash_sequence IS NULL AND o.kind IN ('concept','note','block')
        AND NOT EXISTS(SELECT 1 FROM relations WHERE id=o.id) AND NOT EXISTS(SELECT 1 FROM predicates WHERE id=o.id)"))?;
    let mut headers = previous.query([inv.sequence])?;
    while let Some(row) = headers.next()? {
        let key = digest(OBJECTS, row.get_ref(0)?.as_str().map_err(|_| bad())?);
        if !inv.hashes.contains(&key) {
            return Ok(None);
        }
        patch.remove.push(key);
    }
    let touched: usize = db.query_row(
        &format!("{WINDOW} SELECT count(*) FROM touched"),
        [inv.sequence],
        |r| r.get(0),
    )?;
    if touched == 0 || touched != patch.remove.len() {
        return Ok(None);
    }
    let mut size = 0;
    for (i, (table, columns, _)) in TABLES.iter().enumerate() {
        let filter = match *table {
            "actors" => "id IN (SELECT actor FROM changes WHERE seq>?1)",
            "objects" => "id IN (SELECT object_id FROM touched)",
            "revisions" => "id IN fresh",
            "changes" | "change_items" => "seq>?1",
            "spans" => "revision_id IN fresh",
            _ => continue,
        };
        let mut stmt = db.prepare(&format!(
            "{WINDOW} SELECT json_array({columns}) FROM {table} WHERE {filter}"
        ))?;
        let mut rows = stmt.query([inv.sequence])?;
        while let Some(row) = rows.next()? {
            let text = row.get_ref(0)?.as_str().map_err(|_| bad())?;
            if *table == "actors" && inv.hashes.contains(&digest(i, text)) {
                continue;
            }
            size += text.len();
            if size > DELTA_LIMIT {
                return Err(bad());
            }
            patch.add.push((i, text.to_owned()));
        }
    }
    patch.target = target(&patch)?;
    Ok(Some(patch))
}

pub(super) fn checkpoint(db: &Connection) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT digest FROM checkpoint UNION ALL
         SELECT digest FROM edit_checkpoint WHERE digest IS NOT NULL LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?)
}

pub(super) fn validate(db: &Connection, d: &Delta, sequence: i64) -> Result<usize> {
    if d.sequence <= sequence
        || d.sequence - sequence > MAX_EDITS
        || d.remove.is_empty()
        || target(d)? != d.target
    {
        return Err(bad());
    }
    let mut objects = 0;
    let mut changes = 0;
    for (i, _) in &d.add {
        match TABLES.get(*i).ok_or_else(bad)?.0 {
            "objects" => objects += 1,
            "changes" => changes += 1,
            "actors" | "revisions" | "change_items" | "spans" => (),
            _ => return Err(bad()),
        }
    }
    if objects != d.remove.len() || changes != d.sequence - sequence {
        return Err(bad());
    }
    let before: usize = db.query_row(
        "SELECT coalesce((SELECT rows FROM edit_checkpoint),(SELECT count(*) FROM mirror_rows))",
        [],
        |r| r.get(0),
    )?;
    let rows = before + d.add.len() - objects;
    let header = serde_json::to_vec(&Inventory {
        format: super::FORMAT,
        library: d.library.clone(),
        sequence: d.sequence,
        hashes: BTreeSet::new(),
    })?;
    // Each JSON digest is 64 hex characters, two quotes and a comma except the last.
    if header.len() + 67 * rows - 1 > INVENTORY_LIMIT {
        return Err(bad());
    }
    Ok(rows)
}

pub(super) fn advance(db: &Connection, fields: &[Sql]) -> Result<i64> {
    let [id, kind, revision, version, created, Sql::Null, inbox] = fields else {
        return Err(bad());
    };
    let rowid = db
        .prepare_cached(
            "UPDATE objects SET current_revision=?1, version=?2
         WHERE id=?3 AND kind=?4 AND created_sequence=?5 AND inbox=?6
           AND version<?2 AND trash_sequence IS NULL AND kind IN ('note','concept','block')
         RETURNING rowid",
        )?
        .query_row(params![revision, version, id, kind, created, inbox], |r| {
            r.get(0)
        })?;
    db.execute("INSERT INTO search_changes VALUES(?)", [id])?;
    Ok(rowid)
}

pub(super) fn reindex(db: &Connection) -> Result<()> {
    // A title or block body may have changed; alias membership cannot have.
    db.execute_batch(
        "UPDATE search_fts SET (title,body)=(
            SELECT r.title,r.content FROM objects o JOIN revisions r ON r.id=o.current_revision
            WHERE o.id=search_fts.object_id)
         WHERE rowid IN (SELECT rowid FROM objects WHERE id IN search_changes);
         -- Only an untitled note can acquire its first searchable field here.
         -- Notes have direct aliases but cannot participate in a concept merge.
         INSERT INTO search_fts(rowid,object_id,title,aliases)
         SELECT o.rowid,o.id,r.title,
                (SELECT group_concat(spelling,' ' ORDER BY spelling) FROM aliases WHERE object_id=o.id)
         FROM objects o JOIN revisions r ON r.id=o.current_revision
         WHERE o.id IN search_changes AND o.kind='note' AND r.title IS NOT NULL
           AND NOT EXISTS(SELECT 1 FROM search_fts WHERE rowid=o.rowid);
         DELETE FROM search_changes;"
    )?;
    Ok(())
}
