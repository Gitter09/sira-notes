use crate::{ClientQuery, ClientReply, Error, Library, Result, assets, knowledge, store};
use rusqlite::{
    Connection, OptionalExtension, TransactionBehavior, params_from_iter, types::Value as Sql,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

const FORMAT: u32 = 1;
mod edits;
mod history;
pub use history::{HistoryFilter, HistoryPage, HistoryRow};
mod reader;
pub(crate) use reader::matches_passage;
pub use reader::{ReadingPage, ReadingPassage, ShelfPage, ShelfRow};
const INVENTORY_LIMIT: usize = 32 * 1024 * 1024;
const DELTA_LIMIT: usize = 64 * 1024 * 1024;
// Only read-model columns cross the device boundary. Keep ID/version skeletons for
// hidden endpoints so an old citation cannot become a dangling foreign key.
const TABLES: &[(&str, &str, &str)] = &[
    ("actors", "id,kind,display_label,provider,model", ""),
    (
        "objects",
        "id,kind,current_revision,version,created_sequence,CASE WHEN id IN masked THEN coalesce(trash_sequence,created_sequence) ELSE NULL END,inbox",
        "",
    ),
    (
        "revisions",
        // A hidden note loses its link in the projection. Preserve only the processing
        // fact on the visible capture, never the hidden note's identity or content.
        "id,object_id,version,seq,author,iif(object_id IN masked,NULL,title),format,iif(object_id IN masked,NULL,content),
         CASE WHEN object_id IN masked THEN '{}'
              WHEN format='capture' AND EXISTS(
                SELECT 1 FROM relations link JOIN objects n ON n.id=link.subject
                WHERE link.target=revisions.object_id AND link.predicate='derived_from'
                  AND link.review_state='accepted' AND link.retired_sequence IS NULL
                  AND n.kind='note' AND n.id IN masked)
              THEN json_set(metadata,'$.processed_without_target',1) || '' ELSE metadata END",
        "",
    ),
    (
        "changes",
        "seq,actor,recorded_at,operation,object_id,old_version,new_version",
        "",
    ),
    ("change_items", "seq,object_id,old_version,new_version", ""),
    (
        "captures",
        "id,origin_device,captured_at,payload_version,manifest_digest,metadata",
        "WHERE id NOT IN masked",
    ),
    (
        "assets",
        "digest,size_bytes,media_type",
        "WHERE digest IN media",
    ),
    (
        "capture_assets",
        "capture_id,position,role,digest,media_type",
        "WHERE capture_id NOT IN masked",
    ),
    (
        "revision_assets",
        "revision_id,digest",
        "WHERE revision_id IN (SELECT id FROM revisions WHERE object_id NOT IN masked)",
    ),
    (
        "blocks",
        "id,parent_id,position,style",
        "WHERE id NOT IN masked",
    ),
    (
        "spans",
        "revision_id,start_byte,end_byte,target_id,pinned_revision",
        "WHERE revision_id IN (SELECT id FROM revisions WHERE object_id NOT IN masked)",
    ),
    (
        "sources",
        "id,media_kind,identity_key",
        "WHERE id NOT IN masked",
    ),
    (
        "anchors",
        "id,target_revision,selector_json,verified",
        "WHERE id NOT IN masked",
    ),
    (
        "predicates",
        "id,key,label,inverse_label,symmetric,subject_kind,target_kind",
        "",
    ),
    (
        "relations",
        "id,subject,predicate,target,qualifiers,valid_from,valid_to,origin_actor,review_state,reviewer,recorded_sequence,retired_sequence",
        "WHERE id NOT IN masked",
    ),
    (
        "evidence",
        "relation_id,revision_id,stance,excerpt_id",
        "WHERE relation_id NOT IN masked AND (excerpt_id IS NULL OR excerpt_id NOT IN masked) AND revision_id IN (SELECT id FROM revisions WHERE object_id NOT IN masked)",
    ),
    (
        "conversations",
        "id,host,profile,session_id",
        "WHERE id NOT IN masked",
    ),
    (
        "messages",
        "id,conversation_id,entry_id,selection_key,parent_key,ancestor_id,role,event_time,gap,model,span_json",
        "WHERE id NOT IN masked",
    ),
    (
        "external_refs",
        "adapter,origin_namespace,external_id,object_id",
        "WHERE object_id NOT IN masked",
    ),
    (
        "aliases",
        "object_id,spelling",
        "WHERE object_id NOT IN masked",
    ),
    ("properties", "id,name,value_kind,options", ""),
    (
        "type_properties",
        "type_id,property_id",
        "WHERE type_id NOT IN masked",
    ),
    (
        "object_types",
        "object_id,type_id",
        "WHERE object_id NOT IN masked AND type_id NOT IN masked",
    ),
    (
        "property_values",
        "object_id,property_id,value_json",
        "WHERE object_id NOT IN masked",
    ),
    (
        "merges",
        "seq,loser,survivor,undone",
        "WHERE undone IS NULL",
    ),
];
const SCOPE:&str="WITH masked(id) AS (SELECT id FROM hidden_objects UNION SELECT id FROM relations WHERE subject IN hidden_objects OR target IN hidden_objects),
 media(digest) AS (SELECT digest FROM capture_assets WHERE capture_id NOT IN masked UNION SELECT a.digest FROM revision_assets a JOIN revisions r ON r.id=a.revision_id WHERE r.object_id NOT IN masked)";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Inventory {
    format: u32,
    library: String,
    sequence: i64,
    hashes: BTreeSet<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Delta {
    format: u32,
    library: String,
    sequence: i64,
    base: String,
    target: String,
    remove: Vec<String>,
    add: Vec<(usize, String)>,
}
fn bad() -> Error {
    Error::Corrupt("invalid mirror projection".into())
}
fn mismatch() -> Error {
    Error::Conflict("mirror base or library changed".into())
}
fn hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}
fn fingerprint(inv: &Inventory) -> Result<String> {
    Ok(hash(&serde_json::to_vec(inv)?))
}
fn capped(bytes: Vec<u8>, limit: usize) -> Result<Vec<u8>> {
    if bytes.len() > limit {
        Err(Error::Invalid("mirror transfer exceeds size limit".into()))
    } else {
        Ok(bytes)
    }
}
fn inventory(db: &Connection) -> Result<Inventory> {
    let (library, sequence) = db.query_row("SELECT id,seq FROM library", [], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    let hashes = db
        .prepare("SELECT digest FROM mirror_rows")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Inventory {
        format: FORMAT,
        library,
        sequence,
        hashes,
    })
}
fn digest(table: usize, row: &str) -> String {
    let mut h = Sha256::new();
    h.update((table as u32).to_be_bytes());
    h.update(row);
    hex::encode(h.finalize())
}
/// One authorized receiver session. Losing this cache costs a digest inventory,
/// not a full content transfer. Never treat a sent delta as acknowledged.
#[derive(Default)]
pub struct MirrorFeed {
    latest: Option<(String, Inventory)>,
}
impl MirrorFeed {
    pub fn delta(&mut self, source: &Library, bytes: &[u8]) -> Result<Vec<u8>> {
        if bytes.len() > INVENTORY_LIMIT {
            return Err(bad());
        }
        // Old receivers treat a prefixed key as a cache miss and ask for v1 inventory.
        let mut edits_supported = false;
        let supplied: Inventory;
        let (inv, checkpoint) = if bytes.first() == Some(&b'"') {
            let checkpoint: String = serde_json::from_slice(bytes)?;
            let checkpoint = if let Some(key) = checkpoint.strip_prefix("edits:") {
                edits_supported = true;
                key.to_owned()
            } else {
                checkpoint
            };
            let (_, cached) = self
                .latest
                .as_ref()
                .filter(|(key, _)| key == &checkpoint)
                .ok_or_else(|| Error::NotFound("inventory required".into()))?;
            (cached, Some(checkpoint))
        } else {
            supplied = serde_json::from_slice(bytes)?;
            (&supplied, None)
        };
        if inv.format != FORMAT {
            return Err(Error::Unsupported("mirror format".into()));
        }
        let tx = source.conn.unchecked_transaction()?;
        let (library, sequence): (String, i64) =
            tx.query_row("SELECT id,seq FROM library", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        if library != inv.library || sequence < inv.sequence {
            return Err(mismatch());
        }
        let base = match checkpoint {
            Some(key) => key,
            None => fingerprint(inv)?,
        };
        if self.latest.as_ref().is_some_and(|(key, _)| key == &base) && sequence == inv.sequence {
            return Ok(serde_json::to_vec(&Delta {
                format: FORMAT,
                library,
                sequence,
                target: base.clone(),
                base,
                remove: vec![],
                add: vec![],
            })?);
        }
        if edits_supported
            && sequence - inv.sequence <= edits::MAX_EDITS
            && let Some(patch) = edits::project(&tx, inv, &base, sequence)?
        {
            let response = capped(serde_json::to_vec(&patch)?, DELTA_LIMIT)?;
            let (key, next) = self.latest.as_mut().ok_or_else(bad)?;
            for old in patch.remove {
                next.hashes.remove(&old);
            }
            for (i, row) in patch.add {
                next.hashes.insert(digest(i, &row));
            }
            next.sequence = sequence;
            *key = patch.target;
            return Ok(response);
        }
        let mut hashes = BTreeSet::new();
        let mut add = Vec::new();
        let mut size = 0;
        for (i, (table, columns, filter)) in TABLES.iter().enumerate() {
            let mut stmt = tx.prepare(&format!(
                "{SCOPE} SELECT json_array({columns}) FROM {table} {filter}"
            ))?;
            let mut rows = stmt.query([])?;
            while let Some(r) = rows.next()? {
                let row = r.get_ref(0)?.as_str().map_err(|_| bad())?;
                let key = digest(i, row);
                if !inv.hashes.contains(&key) {
                    size += row.len();
                    if size > DELTA_LIMIT {
                        return Err(bad());
                    }
                    add.push((i, row.to_owned()));
                }
                hashes.insert(key);
            }
        }
        let remove = inv.hashes.difference(&hashes).cloned().collect();
        let next = Inventory {
            format: FORMAT,
            library: library.clone(),
            sequence,
            hashes,
        };
        let target = fingerprint(&next)?;
        let response = capped(
            serde_json::to_vec(&Delta {
                format: FORMAT,
                library,
                sequence,
                base,
                target: target.clone(),
                remove,
                add,
            })?,
            DELTA_LIMIT,
        )?;
        self.latest = Some((target, next));
        Ok(response)
    }
}
impl Library {
    pub fn mirror_asset(&self, digest: &str) -> Result<File> {
        assets::check_digest(digest)?;
        if !self
            .conn
            .prepare(&format!("{SCOPE} SELECT 1 FROM media WHERE digest=?"))?
            .exists([digest])?
        {
            return Err(Error::NotFound("attachment unavailable".into()));
        }
        assets::open_regular(&self.root.join("assets").join(digest))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum MirrorUpdate {
    Updated,
    CleanupPending,
    PublicationUnconfirmed,
}

// The original layout has no pointer. Only an authorized, validated replacement
// publishes one. Never choose a directory just because it survived a crash.
fn active_root(root: &Path) -> Result<PathBuf> {
    if root.join("library.sqlite3").exists() {
        return Err(mismatch());
    }
    match fs::read_to_string(root.join("current")) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(root.to_owned()),
        Err(e) => Err(e.into()),
        Ok(name) => {
            if !crate::capture::is_uuid_v7(&name) {
                return Err(bad());
            }
            let path = root.join(name);
            assets::require_dir(&path)?;
            if !path.join("mirror.sqlite3").is_file() {
                return Err(bad());
            }
            Ok(path)
        }
    }
}

/// Never a Library: no write API, delivery queue, or shared database filename.
pub struct Mirror {
    db: Connection,
    root: PathBuf,
}
impl Mirror {
    pub fn open(root: &Path, library: &str) -> Result<Self> {
        if !crate::capture::is_uuid_v7(library) {
            return Err(mismatch());
        }
        fs::create_dir_all(root)?;
        assets::require_dir(root)?;
        let active = active_root(root)?;
        let root = active.as_path();
        if root.join("library.sqlite3").exists()
            || (!root.join("mirror.sqlite3").exists()
                && root.read_dir()?.next().transpose()?.is_some())
        {
            return Err(mismatch());
        }
        fs::create_dir_all(root.join("assets"))?;
        assets::require_dir(&root.join("assets"))?;
        let mut db = Connection::open(root.join("mirror.sqlite3"))?;
        store::configure(&db)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: usize = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version == 0 {
            store::apply_migrations(&tx, 0)?;
            tx.execute_batch("DELETE FROM predicates;
          CREATE TABLE mirror_rows(digest TEXT PRIMARY KEY,table_no INTEGER NOT NULL,record_id INTEGER NOT NULL) STRICT;
          CREATE TABLE cached(digest TEXT PRIMARY KEY) STRICT;
          CREATE TABLE checkpoint(singleton INTEGER PRIMARY KEY CHECK(singleton=1), digest TEXT NOT NULL) STRICT;")?;
            tx.execute("INSERT INTO library VALUES (?,0)", [library])?;
        }
        if !tx
            .prepare("SELECT 1 FROM library WHERE id=?")?
            .exists([library])?
        {
            return Err(mismatch());
        }
        // v4 only appends projected tables and rebuilds the derived search index.
        // v5 only changes the non-projected outbox. Both preserve mirror row IDs.
        if matches!(version, 3 | 4) && store::LATEST == 5 {
            store::apply_migrations(&tx, version)?;
            if tx.prepare("PRAGMA foreign_key_check")?.exists([])? {
                return Err(bad());
            }
            let checkpoint: Option<String> = tx
                .query_row("SELECT digest FROM checkpoint", [], |r| r.get(0))
                .optional()?;
            if let Some(key) = checkpoint
                && key != fingerprint(&inventory(&tx)?)?
            {
                return Err(bad());
            }
        } else if version != 0 && version != store::LATEST {
            return Err(Error::Unsupported(
                "offline library needs an authorized refresh".into(),
            ));
        }
        // Deferred foreign keys probe these child rows for every parent inserted.
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS mirror_refresh(singleton INTEGER PRIMARY KEY CHECK(singleton=1), at_ms INTEGER NOT NULL) STRICT;
             CREATE INDEX IF NOT EXISTS mirror_change_object ON changes(object_id);
             CREATE INDEX IF NOT EXISTS mirror_created ON objects(created_sequence);
             CREATE INDEX IF NOT EXISTS mirror_trashed ON objects(trash_sequence) WHERE trash_sequence IS NOT NULL;
             CREATE INDEX IF NOT EXISTS mirror_revision_seq ON revisions(seq);",
        )?;
        // Keep chained checkpoints separate. Older readers then see no v1
        // checkpoint and send the full inventory, never a stale digest.
        tx.execute_batch("CREATE TEMP TABLE search_changes(id TEXT PRIMARY KEY);")?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS edit_checkpoint(
                singleton INTEGER PRIMARY KEY CHECK(singleton=1), digest TEXT, rows INTEGER NOT NULL) STRICT;
            CREATE TRIGGER IF NOT EXISTS reset_edit_checkpoint AFTER INSERT ON checkpoint
            BEGIN DELETE FROM edit_checkpoint; END;")?;
        // A downgraded v1 writer also fires the trigger, invalidating the FTS
        // rowid mapping and count. Our v1 apply recreates both before commit.
        if version == 3
            || tx
                .prepare(
                    "SELECT 1 FROM checkpoint WHERE NOT EXISTS(SELECT 1 FROM edit_checkpoint)",
                )?
                .exists([])?
        {
            // Older FTS rowids were unrelated to object rowids. Rebuild once
            // in the upgrade transaction, without changing any source rows.
            tx.execute_batch(
                "DELETE FROM search_fts; INSERT INTO search_changes SELECT id FROM objects;",
            )?;
            knowledge::index_mirror_changes(&tx)?;
            tx.execute(
                "INSERT OR REPLACE INTO edit_checkpoint SELECT 1,NULL,count(*) FROM mirror_rows",
                [],
            )?;
        }
        tx.commit()?;
        db.execute_batch("CREATE TEMP VIEW offline_revision_assets AS SELECT * FROM revision_assets JOIN cached USING(digest);")?;
        // Full comparisons replace rows. Redirects affect both
        // endpoints, including a survivor whose own revision hasn't changed.
        for (table, columns) in [
            ("objects", &["id"][..]),
            ("aliases", &["object_id"][..]),
            ("merges", &["loser", "survivor"][..]),
        ] {
            for (event, row) in [("INSERT", "NEW"), ("DELETE", "OLD")] {
                let values = columns
                    .iter()
                    .map(|name| format!("({row}.{name})"))
                    .collect::<Vec<_>>()
                    .join(",");
                db.execute_batch(&format!(
                    "CREATE TEMP TRIGGER dirty_{table}_{event} AFTER {event} ON main.{table}
                    BEGIN INSERT OR IGNORE INTO search_changes VALUES {values}; END;"
                ))?;
            }
        }
        let mut mirror = Self {
            db,
            root: root.to_owned(),
        };
        // Metadata, not the presence of bytes, controls access. Retry on each open.
        mirror.cleanup();
        Ok(mirror)
    }

    fn incompatible_sequence(root: &Path, library: &str) -> Result<i64> {
        assets::require_dir(root)?;
        let db = Connection::open_with_flags(
            active_root(root)?.join("mirror.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        let version: usize = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version == 0
            || version == store::LATEST
            || (matches!(version, 3 | 4) && store::LATEST == 5)
        {
            return Err(mismatch());
        }
        db.query_row("SELECT seq FROM library WHERE id=?", [library], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or_else(mismatch)
    }

    pub fn replacement_inventory(root: &Path, library: &str) -> Result<Vec<u8>> {
        Self::incompatible_sequence(root, library)?;
        Ok(serde_json::to_vec(&Inventory {
            format: FORMAT,
            library: library.to_owned(),
            sequence: 0,
            hashes: BTreeSet::new(),
        })?)
    }

    pub fn replace(root: &Path, library: &str, delta: &[u8]) -> Result<MirrorUpdate> {
        let previous = Self::incompatible_sequence(root, library)?;
        let name = uuid::Uuid::now_v7().to_string();
        let stage = tempfile::Builder::new()
            .prefix(&name)
            .rand_bytes(0)
            .tempdir_in(root)?;
        let mut candidate = Self::open(stage.path(), library)?;
        let update = candidate.apply(delta)?;
        let status = candidate.query(ClientQuery::Status)?;
        if status.library_id != library || status.sequence < previous {
            return Err(mismatch());
        }
        candidate.query(ClientQuery::Search(serde_json::json!({"text":"probe"})))?;
        drop(candidate);
        File::open(stage.path())?.sync_all()?;
        let mut pointer = tempfile::NamedTempFile::new_in(root)?;
        pointer.write_all(name.as_bytes())?;
        pointer.as_file().sync_all()?;
        if Self::incompatible_sequence(root, library)? != previous {
            return Err(mismatch());
        }
        let directory = File::open(root)?;
        directory.sync_all()?;
        pointer.persist(root.join("current")).map_err(|e| e.error)?;
        let _published = stage.keep();
        // Rename is visible already. An fsync failure cannot be reported as a rollback.
        Ok(match directory.sync_all() {
            Ok(()) => update,
            Err(_) => MirrorUpdate::PublicationUnconfirmed,
        })
    }
    pub fn query(&self, request: ClientQuery) -> Result<ClientReply> {
        request.execute(&self.db)
    }
    /// Resolve phone-local shortcuts in one snapshot. Never retain a masked title.
    pub fn reading_titles(
        &self,
        ids: &[String],
    ) -> Result<std::collections::HashMap<String, String>> {
        if ids.len() > 64 || ids.iter().any(|id| id.len() > 128) {
            return Err(Error::Invalid(
                "too many or invalid reading shortcuts".into(),
            ));
        }
        let mut stmt = self.db.prepare(&format!(
            "{} SELECT o.id,coalesce(nullif(r.title,''),json_extract(r.metadata,'$.url'),o.kind)
             FROM json_each(?) j JOIN public o ON o.id=j.value
             JOIN revisions r ON r.id=o.current_revision",
            crate::query::VISIBILITY
        ))?;
        Ok(stmt
            .query_map([serde_json::to_string(ids)?], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn checkpoint(&self) -> Result<Vec<u8>> {
        match edits::checkpoint(&self.db)? {
            Some(key) => Ok(serde_json::to_vec(&format!("edits:{key}"))?),
            None => self.inventory(),
        }
    }
    pub fn inventory(&self) -> Result<Vec<u8>> {
        let tx = self.db.unchecked_transaction()?;
        capped(serde_json::to_vec(&inventory(&tx)?)?, INVENTORY_LIMIT)
    }
    pub fn apply(&mut self, bytes: &[u8]) -> Result<MirrorUpdate> {
        if bytes.len() > DELTA_LIMIT {
            return Err(bad());
        }
        let delta: Delta = serde_json::from_slice(bytes)?;
        let editing = delta.format == edits::FORMAT;
        if !editing && delta.format != FORMAT {
            return Err(Error::Unsupported("mirror format".into()));
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sequence: i64 = tx
            .query_row(
                "SELECT seq FROM library WHERE id=?",
                [&delta.library],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(mismatch)?;
        tx.execute("INSERT OR REPLACE INTO mirror_refresh VALUES(1, CAST(unixepoch('subsec')*1000 AS INTEGER))", [])?;
        let current = edits::checkpoint(&tx)?;
        if delta.sequence < sequence {
            return Err(mismatch());
        }
        if current.as_deref() != Some(&delta.base) {
            // A restarted receiver has only the canonical v1 inventory, not the chain.
            if editing || fingerprint(&inventory(&tx)?)? != delta.base {
                return Err(mismatch());
            }
        } else if !editing
            && delta.remove.is_empty()
            && delta.add.is_empty()
            && delta.base == delta.target
            && sequence == delta.sequence
        {
            tx.commit()?;
            return Ok(self.cleanup());
        }
        let rows = if editing {
            Some(edits::validate(&tx, &delta, sequence)?)
        } else {
            None
        };
        tx.execute_batch("PRAGMA defer_foreign_keys=ON")?;
        let changed = !delta.remove.is_empty() || !delta.add.is_empty();
        let mut advancing = BTreeSet::new();
        for key in delta.remove {
            let (i, row): (usize, i64) = tx
                .prepare_cached(
                    "DELETE FROM mirror_rows WHERE digest=? RETURNING table_no,record_id",
                )?
                .query_row([key], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?
                .ok_or_else(bad)?;
            let table = TABLES.get(i).ok_or_else(bad)?.0;
            if editing {
                if table != "objects" || !advancing.insert(row) {
                    return Err(bad());
                }
                continue;
            }
            if tx
                .prepare_cached(&format!("DELETE FROM {table} WHERE rowid=?"))?
                .execute([row])?
                != 1
            {
                return Err(bad());
            }
        }
        let mut inserts = [const { None }; TABLES.len()];
        let mut track = tx.prepare_cached("INSERT INTO mirror_rows VALUES (?,?,?)")?;
        for (i, row) in delta.add {
            let table = TABLES.get(i).ok_or_else(bad)?.0;
            let values: Vec<Value> = serde_json::from_str(&row)?;
            if values.len() > 32 {
                return Err(bad());
            }
            let fields = values
                .into_iter()
                .map(|v| match v {
                    Value::String(s) => Ok(Sql::Text(s)),
                    Value::Null => Ok(Sql::Null),
                    Value::Number(n) => n.as_i64().map(Sql::Integer).ok_or_else(bad),
                    _ => Err(bad()),
                })
                .collect::<Result<Vec<_>>>()?;
            if editing && table == "objects" {
                let rowid = edits::advance(&tx, &fields)?;
                if !advancing.remove(&rowid) {
                    return Err(bad());
                }
                track.execute((digest(i, &row), i, rowid))?;
                continue;
            }
            let stmt = match &mut inserts[i] {
                Some(stmt) => stmt,
                slot => {
                    let values = vec!["?"; fields.len()].join(",");
                    slot.insert(tx.prepare(&format!("INSERT INTO {table} VALUES ({values})"))?)
                }
            };
            let rowid = stmt.insert(params_from_iter(fields))?;
            track.execute((digest(i, &row), i, rowid))?;
        }
        drop(track);
        drop(inserts);
        tx.execute("UPDATE library SET seq=?", [delta.sequence])?;
        if let Some(rows) = rows {
            edits::reindex(&tx)?;
            tx.execute("DELETE FROM checkpoint", [])?;
            tx.execute(
                "INSERT OR REPLACE INTO edit_checkpoint VALUES(1,?,?)",
                (&delta.target, rows),
            )?;
        } else {
            let snapshot = inventory(&tx)?;
            let after = serde_json::to_vec(&snapshot)?;
            if hash(&after) != delta.target || after.len() > INVENTORY_LIMIT {
                return Err(bad());
            }
            tx.execute(
                "INSERT OR REPLACE INTO checkpoint VALUES(1,?)",
                [delta.target],
            )?;
            tx.execute(
                "INSERT OR REPLACE INTO edit_checkpoint VALUES(1,NULL,?)",
                [snapshot.hashes.len()],
            )?;
            if changed {
                if tx.prepare("PRAGMA foreign_key_check")?.exists([])? {
                    return Err(bad());
                }
                tx.execute(
                    "DELETE FROM cached WHERE digest NOT IN (SELECT digest FROM assets)",
                    [],
                )?;
                knowledge::index_mirror_changes(&tx)?;
            }
        }
        tx.commit()?;
        Ok(self.cleanup())
    }

    fn cleanup(&mut self) -> MirrorUpdate {
        match self.prune() {
            Ok(()) => MirrorUpdate::Updated,
            Err(_) => MirrorUpdate::CleanupPending,
        }
    }
    fn prune(&mut self) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut known = tx.prepare("SELECT 1 FROM cached WHERE digest=?")?;
        for file in self.root.join("assets").read_dir()? {
            let file = file?;
            let name = file.file_name();
            let Some(s) = name.to_str() else { continue };
            if assets::check_digest(s).is_ok() && !known.exists([s])? {
                fs::remove_file(file.path())?;
            }
        }
        Ok(())
    }
    pub fn cache_asset(&mut self, digest: &str, path: &Path) -> Result<()> {
        assets::check_digest(digest)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let size: u64 = tx
            .query_row(
                "SELECT size_bytes FROM assets WHERE digest=?",
                [digest],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| Error::NotFound("attachment unavailable".into()))?;
        assets::install_verified(&self.root, path, digest, size)?;
        tx.execute("INSERT OR IGNORE INTO cached VALUES (?)", [digest])?;
        tx.commit()?;
        Ok(())
    }
    pub fn asset_path(&self, digest: &str) -> Result<PathBuf> {
        assets::check_digest(digest)?;
        if !self
            .db
            .prepare("SELECT 1 FROM cached JOIN assets USING(digest) WHERE digest=?")?
            .exists([digest])?
        {
            return Err(Error::NotFound("attachment not downloaded".into()));
        }
        let path = self.root.join("assets").join(digest);
        assets::open_regular(&path)?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn bootstrap_sql_work_scales_with_projection_size() -> Result<()> {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };

        let dir = tempfile::tempdir()?;
        let mut mac = Library::init(dir.path().join("mac"))?;
        let mut work = Vec::new();
        let mut edit_work = Vec::new();
        for i in 1..=512 {
            let concept = mac.operate(
                "create",
                json!({"kind":"concept","title":format!("Resolver {i}"),
                "client_id":"scale","request_id":i.to_string()}),
            )?;
            if i % 8 == 0 {
                mac.operate(
                    "update",
                    json!({"action":"alias","id":concept["id"],"spelling":format!("Lookup{i}"),
                    "client_id":"scale","request_id":format!("alias-{i}")}),
                )?;
            }
            if i == 128 || i == 512 {
                let mut phone = Mirror::open(&dir.path().join(i.to_string()), &mac.id()?)?;
                let mut feed = MirrorFeed::default();
                let delta = feed.delta(&mac, &phone.inventory()?)?;
                // Count VM instructions, not time: a full scan per record grows 16x here.
                let ticks = Arc::new(AtomicUsize::new(0));
                let counter = Arc::clone(&ticks);
                phone.db.progress_handler(
                    1000,
                    Some(move || {
                        counter.fetch_add(1, Ordering::Relaxed);
                        false
                    }),
                )?;
                phone.apply(&delta)?;
                work.push(ticks.load(Ordering::Relaxed));
                let hits =
                    phone.query(ClientQuery::Search(json!({"text":format!("Lookup{i}")})))?;
                assert_eq!(hits.result["items"][0]["id"], concept["id"]);
                mac.operate(
                    "update",
                    json!({"action":"edit","id":concept["id"],"expected_version":1,
                    "title":"Edited","client_id":"scale","request_id":format!("edit-{i}")}),
                )?;
                ticks.store(0, Ordering::Relaxed);
                for db in [&mut mac.conn, &mut phone.db] {
                    let counter = ticks.clone();
                    db.progress_handler(
                        100,
                        Some(move || {
                            counter.fetch_add(1, Ordering::Relaxed);
                            false
                        }),
                    )?;
                }
                let edit = feed.delta(&mac, &phone.checkpoint()?)?;
                phone.apply(&edit)?;
                edit_work.push(ticks.load(Ordering::Relaxed));
                mac.conn.progress_handler(0, None::<fn() -> bool>)?;
                assert_eq!(
                    phone
                        .query(ClientQuery::Search(json!({"text":format!("Lookup{i}")})))?
                        .result["items"][0]["id"],
                    concept["id"]
                );
            }
        }
        assert!(work[0] > 0 && work[1] < work[0] * 6, "SQL work: {work:?}");
        assert!(
            edit_work[0] > 0 && edit_work[1] < edit_work[0] * 2,
            "single edit SQL work: {edit_work:?}"
        );
        Ok(())
    }

    #[test]
    fn rejected_edit_commit_preserves_search_and_allows_retry() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut mac = Library::init(dir.path().join("mac"))?;
        let path = dir.path().join("phone");
        let mut phone = Mirror::open(&path, &mac.id()?)?;
        let mut feed = MirrorFeed::default();
        let item = mac.operate(
            "create",
            json!({"kind":"concept","title":"Initial",
            "client_id":"local","request_id":"create"}),
        )?;
        phone.apply(&feed.delta(&mac, &phone.checkpoint()?)?)?;
        let key = phone.checkpoint()?;
        let before = phone.inventory()?;
        mac.operate(
            "update",
            json!({"action":"edit","id":item["id"],"expected_version":1,
            "title":"Corrected","client_id":"local","request_id":"edit"}),
        )?;
        let patch = feed.delta(&mac, &key)?;
        // Abort after applying rows and FTS, just before publishing the new key.
        phone.db.execute_batch(
            "CREATE TEMP TRIGGER interrupt BEFORE INSERT ON edit_checkpoint
            BEGIN SELECT RAISE(ABORT,'interrupted'); END;",
        )?;
        assert!(matches!(phone.apply(&patch), Err(Error::Sql(_))));
        drop(phone);
        let mut phone = Mirror::open(&path, &mac.id()?)?;
        assert_eq!(phone.checkpoint()?, key);
        assert_eq!(phone.inventory()?, before);
        let search = |text: &str| ClientQuery::Search(json!({"text":text}));
        assert_eq!(
            phone.query(search("Initial"))?.result["items"][0]["id"],
            item["id"]
        );
        phone.apply(&patch)?;
        assert_eq!(
            phone.query(search("Corrected"))?.result["items"][0]["id"],
            item["id"]
        );
        Ok(())
    }

    #[test]
    fn storage_full_rolls_back_deletions_and_checkpoint_before_retry() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut mac = Library::init(dir.path().join("mac"))?;
        let path = dir.path().join("mirror");
        let mut phone = Mirror::open(&path, &mac.id()?)?;
        let mut feed = MirrorFeed::default();
        let saved = mac.operate(
            "create",
            json!({"kind":"note","text":"preserved","client_id":"mac","request_id":"old"}),
        )?;
        phone.apply(&feed.delta(&mac, &phone.checkpoint()?)?)?;
        let base = phone.checkpoint()?;
        mac.operate("update",json!({"action":"trash","id":saved["id"],"expected_version":1,"client_id":"mac","request_id":"trash"}))?;
        mac.operate("create",json!({"kind":"note","text":"replacement ".repeat(16384),"client_id":"mac","request_id":"new"}))?;
        let delta = feed.delta(&mac, &base)?;
        let pages: i64 = phone
            .db
            .pragma_query_value(None, "page_count", |r| r.get(0))?;
        phone.db.pragma_update(None, "max_page_count", pages)?;
        assert!(
            matches!(phone.apply(&delta),Err(Error::Sql(e)) if e.sqlite_error_code()==Some(rusqlite::ErrorCode::DiskFull))
        );
        drop(phone);
        let mut phone = Mirror::open(&path, &mac.id()?)?;
        assert_eq!(phone.checkpoint()?, base);
        let old = || ClientQuery::Search(json!({"text":"preserved"}));
        assert_eq!(
            phone.query(old())?.result["items"][0]["id"],
            saved["block_id"]
        );
        phone.apply(&delta)?;
        assert_eq!(phone.query(old())?.result["items"], json!([]));
        assert_ne!(phone.checkpoint()?, base);
        Ok(())
    }
}
