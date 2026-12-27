use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufRead, BufReader, BufWriter, Read, Write},
    path::{Component, Path},
};

use rusqlite::{
    Connection, params_from_iter,
    types::{Value as Sql, ValueRef},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    Error, Library, Result, assets, backup,
    capture::is_uuid_v7,
    document::{Reference, SnapshotBlock},
    knowledge::index_search,
};

const FORMAT: u32 = 1;
const SCHEMA: u32 = 4;
const MAX_LINE: u64 = 64 * 1024 * 1024;
// A format version owns this closed set. Neither SQLite's catalog nor file names
// from the manifest can extend it.
const TABLES: &[&str] = &[
    "library",
    "actors",
    "objects",
    "revisions",
    "captures",
    "assets",
    "capture_assets",
    "changes",
    "requests",
    "receipts",
    "knowledge_clients",
    "change_items",
    "operation_results",
    "blocks",
    "spans",
    "sources",
    "revision_assets",
    "anchors",
    "predicates",
    "relations",
    "evidence",
    "conversations",
    "messages",
    "external_refs",
    "aliases",
    "properties",
    "type_properties",
    "object_types",
    "property_values",
    "merges",
];

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format_version: u32,
    schema_version: u32,
    library_id: String,
    commit_sequence: String,
    files: BTreeMap<String, Entry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    size_bytes: String,
    sha256: String,
    #[serde(deserialize_with = "Option::deserialize")]
    count: Option<String>,
}

impl Library {
    pub fn export(&self, dest: &Path, markdown: bool) -> Result<Value> {
        let (_temp, image, dest) = stage(dest)?;
        fs::remove_dir(image.join("staging"))?;
        let db = self.conn.unchecked_transaction()?;
        let (library_id, seq) = identity(&db)?;
        let source = Directory::open(&self.root)?;
        let mut files = BTreeMap::new();
        copy_assets(&db, &source, &image, &mut files, false)?;
        let result = if markdown {
            crate::markdown::render(&db, &image)?;
            json!({"format":"markdown", "library_id":library_id, "commit_sequence":seq.to_string()})
        } else {
            // A read transaction pins one WAL snapshot. Assets are immutable and
            // there is no asset collector in this schema.
            for &table in TABLES {
                let name = format!("{table}.jsonl");
                let mut output = BufWriter::new(File::create_new(image.join(&name))?);
                let entry = Records::new(&db, table)?.write(&db, &mut output)?;
                output.flush()?;
                files.insert(name, entry);
            }
            let manifest = serde_json::to_value(Manifest {
                format_version: FORMAT,
                schema_version: SCHEMA,
                library_id,
                commit_sequence: seq.to_string(),
                files,
            })?;
            let data = serde_json::to_vec(&manifest)?;
            if data.len() as u64 >= MAX_LINE {
                return Err(corrupt("manifest exceeds format limit"));
            }
            let mut output = File::create_new(image.join("manifest.json"))?;
            output.write_all(&data)?;
            output.write_all(b"\n")?;
            manifest
        };
        db.rollback()?;
        sync_tree(&image)?;
        backup::rename_noreplace(&image, &dest)?;
        assets::sync_dir(dest.parent().expect("destination has a parent"))?;
        Ok(result)
    }

    pub fn import(source: &Path, dest: &Path) -> Result<Self> {
        let (temp, image, dest) = stage(dest)?;
        let source = Directory::open(source)?;
        let mut body = String::new();
        source
            .file("manifest.json")?
            .take(MAX_LINE + 1)
            .read_to_string(&mut body)?;
        if body.len() as u64 > MAX_LINE {
            return Err(corrupt("manifest exceeds format limit"));
        }
        let parsed = crate::parse_input(&body)?;
        if let Some(version) = parsed.get("format_version").and_then(Value::as_u64)
            && version != u64::from(FORMAT)
        {
            return Err(Error::Unsupported("unsupported interchange version".into()));
        }
        let mut manifest: Manifest = serde_json::from_value(parsed)?;
        if manifest.format_version != FORMAT || !(3..=SCHEMA).contains(&manifest.schema_version) {
            return Err(Error::Unsupported("unsupported interchange schema".into()));
        }
        let tables = if manifest.schema_version == 3 {
            &TABLES[..TABLES.iter().position(|t| *t == "aliases").unwrap()]
        } else {
            TABLES
        };
        let expected_sequence: i64 = decimal(&manifest.commit_sequence)?;
        let mut expected = vec!["manifest.json".to_string(), "assets".to_string()];
        let mut asset_names = Vec::new();
        for (name, entry) in &manifest.files {
            assets::check_digest(&entry.sha256)?;
            let _: u64 = decimal(&entry.size_bytes)?;
            if let Some(digest) = name.strip_prefix("assets/") {
                assets::check_digest(digest)?;
                if entry.sha256 != digest || entry.count.is_some() {
                    return Err(corrupt("invalid asset manifest entry"));
                }
                asset_names.push(digest.to_string());
            } else if name
                .strip_suffix(".jsonl")
                .is_some_and(|t| tables.contains(&t))
            {
                let _: u64 = decimal(
                    entry
                        .count
                        .as_deref()
                        .ok_or_else(|| corrupt("missing record count"))?,
                )?;
                expected.push(name.clone());
            } else {
                return Err(corrupt("unexpected interchange path"));
            }
        }
        source.check_names(expected)?;
        source.dir("assets")?.check_names(asset_names)?;

        let root = image.join("library");
        let mut library = Self::init(&root)?;
        let db = library.conn.transaction()?;
        db.execute_batch(
            "PRAGMA defer_foreign_keys = ON;
             CREATE TEMP TABLE seed_predicates AS SELECT * FROM predicates;
             DELETE FROM library;
             DELETE FROM predicates;",
        )?;
        for &table in tables {
            let name = format!("{table}.jsonl");
            let entry = manifest
                .files
                .remove(&name)
                .ok_or_else(|| corrupt("missing record stream"))?;
            Records::new(&db, table)?.load(&db, source.file(&name)?, &entry)?;
        }
        if identity(&db)? != (manifest.library_id, expected_sequence) {
            return Err(corrupt("manifest disagrees with library identity"));
        }
        validate_graph(&db)?;
        crate::identity::validate(&db)?;
        crate::views::validate(&db)?;
        copy_assets(&db, &source, &root, &mut manifest.files, true)?;
        if !manifest.files.is_empty() {
            return Err(corrupt(
                "manifest contains bytes not described by asset records",
            ));
        }
        reindex(&db)?;
        backup::verify(&db)?;
        db.commit()?;
        // Close/checkpoint WAL before publication; never open the destination
        // while the import is still subject to validation.
        let mode: String = library
            .conn
            .query_row("PRAGMA journal_mode = DELETE", [], |r| r.get(0))?;
        if mode != "delete" {
            return Err(corrupt("restored database is not standalone"));
        }
        drop(library);
        backup::publish(temp, &root, &dest)?;
        Self::open(dest)
    }
}

fn corrupt(message: &str) -> Error {
    Error::Corrupt(message.into())
}

fn decimal<T: std::str::FromStr + ToString>(text: &str) -> Result<T> {
    match text.parse::<T>() {
        Ok(value) if text == value.to_string() => Ok(value),
        _ => Err(corrupt("noncanonical decimal integer")),
    }
}

fn identity(db: &Connection) -> Result<(String, i64)> {
    Ok(db.query_row("SELECT id, seq FROM library", [], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })?)
}

struct Records {
    table: &'static str,
    columns: Vec<(String, bool, i64)>,
}

impl Records {
    fn new(db: &Connection, table: &'static str) -> Result<Self> {
        let mut pragma = db.prepare(&format!("PRAGMA table_info({table})"))?;
        let columns = pragma
            .query_map([], |r| {
                Ok((r.get(1)?, r.get::<_, String>(2)? == "INTEGER", r.get(5)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Self { table, columns })
    }

    fn write(&self, db: &Connection, mut output: impl Write) -> Result<Entry> {
        let mut key: Vec<_> = self.columns.iter().filter(|c| c.2 > 0).collect();
        key.sort_unstable_by_key(|c| c.2);
        if key.is_empty() {
            return Err(corrupt("record stream has no primary key"));
        }
        let order = key
            .iter()
            .map(|c| c.0.as_str())
            .collect::<Vec<_>>()
            .join(",");
        let mut statement =
            db.prepare(&format!("SELECT * FROM {} ORDER BY {order}", self.table))?;
        let mut rows = statement.query([])?;
        let mut hash = Sha256::new();
        let mut buffer = Vec::new();
        let mut bytes = 0u64;
        let mut count = 0u64;
        while let Some(row) = rows.next()? {
            let mut value = serde_json::Map::new();
            for (i, (name, _, _)) in self.columns.iter().enumerate() {
                let field = match row.get_ref(i)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(n) => Value::String(n.to_string()),
                    ValueRef::Text(s) => Value::String(
                        std::str::from_utf8(s)
                            .map_err(|_| corrupt("invalid record UTF-8"))?
                            .to_owned(),
                    ),
                    _ => return Err(corrupt("unsupported SQLite record type")),
                };
                value.insert(name.clone(), field);
            }
            encode_line(&value, &mut buffer)?;
            output.write_all(&buffer)?;
            hash.update(&buffer);
            bytes += buffer.len() as u64;
            count += 1;
        }
        Ok(Entry {
            size_bytes: bytes.to_string(),
            sha256: hex::encode(hash.finalize()),
            count: Some(count.to_string()),
        })
    }

    fn load(&self, db: &Connection, input: File, entry: &Entry) -> Result<()> {
        let bytes: u64 = decimal(&entry.size_bytes)?;
        let expected: u64 = decimal(
            entry
                .count
                .as_deref()
                .ok_or_else(|| corrupt("missing record count"))?,
        )?;
        if bytes != input.metadata()?.len() {
            return Err(corrupt("record stream size mismatch"));
        }
        let fields = self
            .columns
            .iter()
            .map(|c| c.0.as_str())
            .collect::<Vec<_>>()
            .join(",");
        let bindings = vec!["?"; self.columns.len()].join(",");
        let mut statement = db.prepare(&format!(
            "INSERT INTO {}({fields}) VALUES ({bindings})",
            self.table
        ))?;
        let mut input = BufReader::new(input);
        let mut line = Vec::new();
        let mut canonical = Vec::new();
        let mut actual_hash = Sha256::new();
        let mut normalized_hash = Sha256::new();
        let mut count = 0;
        let mut remaining = bytes;
        loop {
            line.clear();
            if input
                .by_ref()
                .take(MAX_LINE + 1)
                .read_until(b'\n', &mut line)?
                == 0
            {
                break;
            }
            remaining = remaining
                .checked_sub(line.len() as u64)
                .ok_or_else(|| corrupt("record stream grew"))?;
            if count >= expected || line.len() as u64 > MAX_LINE || line.last() != Some(&b'\n') {
                return Err(corrupt("invalid record framing or count"));
            }
            actual_hash.update(&line);
            let text = std::str::from_utf8(&line).map_err(|_| corrupt("invalid record UTF-8"))?;
            let Value::Object(mut row) = crate::parse_input(text)? else {
                return Err(corrupt("record must be an object"));
            };
            if row.len() != self.columns.len() {
                return Err(corrupt("invalid record fields"));
            }
            encode_line(&row, &mut canonical)?;
            normalized_hash.update(&canonical);
            let fields = self
                .columns
                .iter()
                .map(|(name, integer, _)| match row.remove(name) {
                    Some(Value::Null) => Ok(Sql::Null),
                    Some(Value::String(s)) if *integer => Ok(Sql::Integer(decimal(&s)?)),
                    Some(Value::String(s)) => Ok(Sql::Text(s)),
                    _ => Err(corrupt("invalid record field type")),
                })
                .collect::<Result<Vec<_>>>()?;
            statement.execute(params_from_iter(fields)).map_err(|err| {
                if err.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation) {
                    corrupt("record violates a database constraint")
                } else {
                    err.into()
                }
            })?;
            count += 1;
        }
        if remaining != 0
            || count != expected
            || hex::encode(actual_hash.finalize()) != entry.sha256
        {
            return Err(corrupt("record stream size, count or checksum mismatch"));
        }
        let restored = self.write(db, io::sink())?;
        if restored.count != entry.count
            || restored.sha256 != hex::encode(normalized_hash.finalize())
        {
            return Err(corrupt(
                "restored records differ from the normalized stream",
            ));
        }
        Ok(())
    }
}

fn encode_line(row: &serde_json::Map<String, Value>, buffer: &mut Vec<u8>) -> Result<()> {
    buffer.clear();
    serde_json::to_writer(&mut *buffer, row)?;
    buffer.push(b'\n');
    if buffer.len() as u64 > MAX_LINE {
        return Err(corrupt("record exceeds format limit"));
    }
    Ok(())
}

fn stage(dest: &Path) -> Result<(tempfile::TempDir, std::path::PathBuf, std::path::PathBuf)> {
    // Do not silently reinterpret paths such as `new/..` or `new/.`.
    if dest.components().any(|part| part == Component::ParentDir)
        || dest.as_os_str().as_encoded_bytes().ends_with(b"/.")
    {
        return Err(Error::Invalid("invalid interchange destination".into()));
    }
    backup::stage(dest)
}

fn copy_assets(
    db: &Connection,
    source: &Directory,
    target: &Path,
    files: &mut BTreeMap<String, Entry>,
    restore: bool,
) -> Result<()> {
    let directory = source.dir("assets")?;
    let mut statement = db.prepare("SELECT digest, size_bytes FROM assets ORDER BY digest")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let digest: String = row.get(0)?;
        let size: u64 = row.get(1)?;
        assets::check_digest(&digest)?;
        let key = format!("assets/{digest}");
        if restore {
            let entry = files
                .remove(&key)
                .ok_or_else(|| corrupt("missing asset manifest entry"))?;
            if decimal::<u64>(&entry.size_bytes)? != size {
                return Err(corrupt("asset size disagrees with its record"));
            }
        } else {
            files.insert(
                key,
                Entry {
                    size_bytes: size.to_string(),
                    sha256: digest.clone(),
                    count: None,
                },
            );
        }
        let mut output = File::create_new(target.join("assets").join(&digest))?;
        assets::copy_verified(directory.file(&digest)?, &mut output, &digest, size)?;
        output.sync_all()?;
    }
    Ok(())
}

struct Directory {
    path: std::path::PathBuf,
    #[cfg(unix)]
    fd: File,
}

impl Directory {
    fn open(path: &Path) -> Result<Self> {
        if path.as_os_str().is_empty() || path.components().any(|part| part == Component::ParentDir)
        {
            return Err(Error::Invalid("invalid interchange source path".into()));
        }
        let path = path.components().as_path();
        // macOS exposes these system directories through fixed root aliases.
        // Walk the real components rather than following any symlink.
        #[cfg(target_os = "macos")]
        let alias = ["/tmp", "/var"].into_iter().find_map(|prefix| {
            path.strip_prefix(prefix).ok().map(|suffix| {
                Path::new("/private")
                    .join(prefix.trim_start_matches('/'))
                    .join(suffix)
            })
        });
        #[cfg(target_os = "macos")]
        let path = alias.as_deref().unwrap_or(path);
        #[cfg(unix)]
        let fd = {
            use std::os::unix::fs::OpenOptionsExt;
            let mut fd = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
                .open(if path.is_absolute() { "/" } else { "." })?;
            for part in path.components() {
                if let Component::Normal(name) = part {
                    fd = assets::open_child(&fd, name, libc::O_DIRECTORY)?;
                }
            }
            fd
        };
        #[cfg(not(unix))]
        for prefix in path.ancestors().filter(|p| !p.as_os_str().is_empty()) {
            assets::require_dir(prefix)?;
        }
        Ok(Self {
            path: path.to_owned(),
            #[cfg(unix)]
            fd,
        })
    }

    fn dir(&self, name: &str) -> Result<Self> {
        #[cfg(not(unix))]
        return Self::open(&self.path.join(name));
        #[cfg(unix)]
        Ok(Self {
            path: self.path.join(name),
            fd: assets::open_child(&self.fd, name.as_ref(), libc::O_DIRECTORY)?,
        })
    }

    fn file(&self, name: &str) -> Result<File> {
        #[cfg(not(unix))]
        return assets::open_regular(&self.path.join(name));
        #[cfg(unix)]
        {
            let fd = assets::open_child(&self.fd, name.as_ref(), libc::O_NONBLOCK)?;
            if !fd.metadata()?.is_file() {
                return Err(corrupt("interchange input must be a regular file"));
            }
            Ok(fd)
        }
    }

    fn check_names(&self, mut expected: Vec<String>) -> Result<()> {
        expected.sort_unstable();
        let mut actual = Vec::new();
        for entry in self.path.read_dir()? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| corrupt("invalid file name"))?;
            let kind = entry.file_type()?;
            if (name == "assets" && !kind.is_dir()) || (name != "assets" && !kind.is_file()) {
                return Err(corrupt("unexpected interchange file type"));
            }
            actual.push(name);
        }
        actual.sort_unstable();
        if actual != expected {
            return Err(corrupt("interchange files do not match manifest"));
        }
        Ok(())
    }
}

fn sync_tree(path: &Path) -> Result<()> {
    for entry in path.read_dir()? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            sync_tree(&entry.path())?;
        } else {
            assets::open_regular(&entry.path())?.sync_all()?;
        }
    }
    assets::sync_dir(path)
}

// Validate semantics that SQLite's foreign keys and CHECK constraints cannot
// express. The queries must return no rows.
fn validate_graph(db: &Connection) -> Result<()> {
    let mut identifiers = db.prepare(
        "SELECT id FROM library UNION ALL SELECT id FROM objects UNION ALL SELECT id FROM revisions
         UNION ALL SELECT id FROM predicates UNION ALL SELECT id FROM actors",
    )?;
    let mut rows = identifiers.query([])?;
    while let Some(row) = rows.next()? {
        if !is_uuid_v7(&row.get::<_, String>(0)?) {
            return Err(corrupt("noncanonical record identifier"));
        }
    }
    for (sql, issue) in [
        // A migrated v1 library can have a sequence baseline before its first change.
        ("SELECT 1 FROM library, (SELECT min(seq) AS first, max(seq) AS last, count(*) AS total FROM changes)
          WHERE total>0 AND (seq<>last OR total<>last-first+1)", "invalid library change sequence"),
        ("SELECT 1 FROM objects o JOIN revisions r ON r.object_id=o.id GROUP BY o.id HAVING max(r.version)<>o.version OR count(*)<>o.version OR min(r.seq)<>o.created_sequence", "invalid revision history"),
        ("SELECT 1 FROM revisions r JOIN revisions prev ON prev.object_id=r.object_id AND prev.version=r.version-1 WHERE prev.seq>r.seq", "invalid revision ordering"),
        // Legacy captures recorded just the primary change, without change_items.
        ("SELECT 1 FROM changes c JOIN objects o ON o.id=c.object_id
          LEFT JOIN change_items i ON i.seq=c.seq AND i.object_id=c.object_id
          WHERE CASE WHEN i.seq IS NOT NULL THEN
              i.old_version IS NOT c.old_version OR i.new_version<>c.new_version
          ELSE o.kind<>'capture' OR c.operation NOT IN ('save_capture','import_capture','file_capture')
              OR EXISTS(SELECT 1 FROM change_items other WHERE other.seq=c.seq)
          END", "primary change disagrees with change items"),
        ("WITH transitions AS (
             SELECT seq,object_id,old_version,new_version FROM change_items
             UNION ALL
             SELECT seq,object_id,old_version,new_version FROM changes c
             WHERE NOT EXISTS(SELECT 1 FROM change_items i WHERE i.seq=c.seq)
          )
          SELECT 1 FROM transitions i
          JOIN revisions n ON n.object_id=i.object_id AND n.version=i.new_version
          LEFT JOIN revisions next ON next.object_id=i.object_id AND next.version=i.new_version+1
          WHERE n.seq>i.seq OR next.seq<=i.seq
             OR (n.seq<i.seq AND i.old_version IS NOT i.new_version)
             OR (n.seq=i.seq AND i.old_version IS NOT (
                 SELECT p.version FROM revisions p WHERE p.object_id=i.object_id
                 AND p.version<i.new_version AND p.seq<i.seq ORDER BY p.version DESC LIMIT 1
             ))
          UNION ALL
          SELECT 1 FROM revisions r JOIN changes c ON c.seq=r.seq
          LEFT JOIN change_items i ON i.seq=r.seq AND i.object_id=r.object_id
          WHERE CASE WHEN i.seq IS NOT NULL THEN
              r.version<=coalesce(i.old_version,0) OR r.version>i.new_version
          ELSE EXISTS(SELECT 1 FROM change_items other WHERE other.seq=r.seq)
              OR r.object_id<>c.object_id OR r.version<=coalesce(c.old_version,0) OR r.version>c.new_version
          END", "invalid change item transition"),
        ("SELECT 1 FROM blocks b JOIN objects o ON o.id=b.parent_id WHERE o.kind NOT IN ('note','block')", "invalid block parent"),
        ("SELECT 1 FROM spans s JOIN revisions r ON r.id=s.pinned_revision WHERE r.object_id<>s.target_id", "span pins the wrong object"),
        ("SELECT 1 FROM evidence e JOIN anchors a ON a.id=e.excerpt_id WHERE a.target_revision<>e.revision_id", "evidence excerpt pins the wrong revision"),
        ("SELECT * FROM seed_predicates EXCEPT SELECT * FROM predicates", "built-in predicate definitions differ"),
        ("SELECT 1 FROM predicates p LEFT JOIN seed_predicates s ON s.id=p.id LEFT JOIN objects o ON o.id=p.id
          WHERE s.id IS NULL AND o.kind IS NOT 'concept'", "custom predicate is missing its concept object"),
        ("SELECT 1 FROM relations e JOIN objects o ON o.id=e.id WHERE o.kind<>'concept'", "relation is missing its concept object"),
        ("WITH private_concepts(id) AS (
             SELECT o.id FROM objects o WHERE o.kind='concept' AND
             (EXISTS(SELECT 1 FROM predicates p WHERE p.id=o.id) OR EXISTS(SELECT 1 FROM relations e WHERE e.id=o.id))
          )
          SELECT 1 FROM relations r JOIN predicates p ON p.key=r.predicate
          JOIN objects s ON s.id=r.subject JOIN objects t ON t.id=r.target
          WHERE r.subject IN private_concepts OR r.target IN private_concepts
          OR s.trash_sequence<=r.recorded_sequence OR t.trash_sequence<=r.recorded_sequence
          OR (p.symmetric=1 AND r.subject>=r.target) OR NOT (
              ((p.subject_kind IS NULL OR p.subject_kind=s.kind) AND (p.target_kind IS NULL OR p.target_kind=t.kind))
              OR (p.symmetric=1 AND (p.subject_kind IS NULL OR p.subject_kind=t.kind) AND (p.target_kind IS NULL OR p.target_kind=s.kind))
          )
          UNION ALL
          SELECT 1 FROM evidence e JOIN revisions r ON r.id=e.revision_id
          WHERE r.object_id IN private_concepts", "invalid relation endpoints or evidence owner"),
        ("SELECT 1 FROM relations r JOIN actors origin ON origin.id=r.origin_actor
          LEFT JOIN actors reviewer ON reviewer.id=r.reviewer
          WHERE (r.review_state='accepted' AND origin.kind<>'human' AND reviewer.kind IS NOT 'human')
             OR (r.reviewer IS NOT NULL AND (reviewer.kind IS NOT 'human' OR r.review_state<>'accepted'))",
          "invalid relation approval provenance"),
        ("SELECT 1 FROM knowledge_clients k JOIN actors a ON a.id=k.actor WHERE k.kind<>a.kind OR length(trim(k.client_id))=0", "invalid client attribution"),
        ("SELECT 1 FROM requests r JOIN knowledge_clients k ON k.actor=r.client_id
          LEFT JOIN operation_results o ON o.client_id=r.client_id AND o.request_id=r.request_id
          WHERE o.request_id IS NULL", "missing operation replay receipt"),
        ("SELECT 1 FROM operation_results o JOIN requests r USING(client_id,request_id)
          JOIN revisions v ON v.object_id=r.result_id AND v.version=r.result_version
          WHERE NOT EXISTS(SELECT 1 FROM knowledge_clients k WHERE k.actor=o.client_id)
          OR json_extract(o.result_json,'$.id') IS NOT r.result_id
          OR json_extract(o.result_json,'$.version') IS NOT r.result_version
          OR json_extract(o.result_json,'$.revision_id') IS NOT v.id", "operation replay receipt has invalid result"),
    ] {
        if db.prepare(sql)?.exists([])? {
            return Err(corrupt(issue));
        }
    }
    for (table, kind) in [
        ("blocks", "block"),
        ("captures", "capture"),
        ("sources", "source"),
        ("anchors", "excerpt"),
        ("conversations", "conversation"),
        ("messages", "message"),
    ] {
        if db.prepare(&format!("SELECT 1 FROM objects o LEFT JOIN {table} t ON t.id=o.id WHERE (o.kind=?1)<>(t.id IS NOT NULL)"))?.exists([kind])? {
            return Err(corrupt("object kind and subtype disagree"));
        }
    }
    for sql in [
        "SELECT id,ancestor_id FROM messages WHERE ancestor_id IS NOT NULL",
        "SELECT subject,target FROM relations WHERE predicate='supersedes' AND retired_sequence IS NULL",
        "SELECT subject,target FROM relations WHERE predicate='part_of' AND retired_sequence IS NULL",
        "SELECT s.live_id,t.live_id FROM relations r JOIN canonical s ON s.id=r.subject JOIN canonical t ON t.id=r.target WHERE predicate='part_of' AND retired_sequence IS NULL",
        "SELECT s.live_id,t.live_id FROM relations r JOIN canonical s ON s.id=r.subject JOIN canonical t ON t.id=r.target WHERE predicate='supersedes' AND retired_sequence IS NULL",
    ] {
        acyclic(db, sql)?;
    }
    validate_documents(db)?;
    validate_conversations(db)?;
    validate_sources(db)?;
    let mut stmt = db.prepare("SELECT a.selector_json, a.verified, r.content FROM anchors a JOIN revisions r ON r.id=a.target_revision")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let selector = crate::parse_input(&row.get::<_, String>(0)?)?;
        let content: Option<String> = row.get(2)?;
        let verified: bool = row.get(1)?;
        if crate::anchor::validate_selector(&selector, content.as_deref())? != verified {
            return Err(corrupt("anchor verification disagrees with saved content"));
        }
    }
    let mut stmt = db.prepare("SELECT qualifiers,valid_from,valid_to FROM relations")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let qualifiers: String = row.get(0)?;
        if !qualifiers.is_empty() {
            let mut value: Value = serde_json::from_str(&qualifiers)?;
            value.sort_all_objects();
            if serde_json::to_string(&value)? != qualifiers {
                return Err(corrupt("noncanonical relation qualifiers"));
            }
        }
        for column in [1, 2] {
            if let Some(time) = row.get::<_, Option<String>>(column)?
                && crate::relation::timestamp(Some(&time))
                    .map_err(|_| corrupt("invalid relation validity time"))?
                    .as_deref()
                    != Some(time.as_str())
            {
                return Err(corrupt("noncanonical relation validity time"));
            }
        }
    }
    Ok(())
}

fn acyclic(db: &Connection, sql: &str) -> Result<()> {
    use std::collections::HashMap;
    let mut stmt = db.prepare(sql)?;
    let mut rows = stmt.query([])?;
    let mut edges: HashMap<String, Vec<String>> = HashMap::new();
    let mut indegree: HashMap<String, usize> = HashMap::new();
    while let Some(row) = rows.next()? {
        let from: String = row.get(0)?;
        let to: String = row.get(1)?;
        indegree.entry(from.clone()).or_default();
        *indegree.entry(to.clone()).or_default() += 1;
        edges.entry(from).or_default().push(to);
    }
    let mut ready: Vec<_> = indegree
        .iter()
        .filter(|(_, n)| **n == 0)
        .map(|(id, _)| id.clone())
        .collect();
    let mut remaining = indegree.len();
    while let Some(id) = ready.pop() {
        remaining -= 1;
        for next in edges.remove(&id).into_iter().flatten() {
            let n = indegree.get_mut(&next).expect("edge target counted");
            *n -= 1;
            if *n == 0 {
                ready.push(next);
            }
        }
    }
    if remaining != 0 {
        return Err(corrupt("cycle in structural or hierarchical graph"));
    }
    Ok(())
}

fn validate_documents(db: &Connection) -> Result<()> {
    use std::collections::{HashMap, HashSet};
    let mut stmt = db.prepare("SELECT b.id,o.current_revision,b.parent_id,b.position,b.style FROM blocks b JOIN objects o ON o.id=b.id")?;
    let mut live = stmt
        .query_map([], |r| {
            let block = SnapshotBlock::from_row(r)?;
            Ok((block.id.clone(), block))
        })?
        .collect::<rusqlite::Result<HashMap<_, _>>>()?;
    let mut stmt = db.prepare("SELECT o.id,r.seq,r.id=o.current_revision,r.metadata FROM objects o JOIN revisions r ON r.object_id=o.id WHERE o.kind='note'")?;
    let mut check = db.prepare("SELECT 1 FROM revisions r JOIN objects o ON o.id=r.object_id WHERE r.id=?1 AND o.id=?2 AND o.kind='block' AND r.seq<=?3")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let seq: i64 = row.get(1)?;
        let current: bool = row.get(2)?;
        let mut metadata = crate::parse_input(&row.get::<_, String>(3)?)?;
        let blocks: Vec<SnapshotBlock> = serde_json::from_value(
            metadata
                .get_mut("blocks")
                .ok_or_else(|| corrupt("missing note snapshot metadata"))?
                .take(),
        )?;
        let mut stack = vec![(id.as_str(), 0)];
        let mut seen = HashSet::new();
        for block in &blocks {
            while stack
                .last()
                .is_some_and(|(parent, _)| *parent != block.parent_id)
            {
                stack.pop();
            }
            let Some((_, position)) = stack.last_mut() else {
                return Err(corrupt("note snapshot is not a tree in preorder"));
            };
            if *position != block.position
                || !seen.insert(&block.id)
                || !matches!(block.style.as_str(), "paragraph" | "heading" | "list")
                || !check.exists(rusqlite::params![block.revision_id, block.id, seq])?
            {
                return Err(corrupt("invalid note snapshot block"));
            }
            *position += 1;
            stack.push((&block.id, 0));
            if current && live.remove(&block.id).as_ref() != Some(block) {
                return Err(corrupt("note snapshot disagrees with the live block tree"));
            }
        }
    }
    if !live.is_empty() {
        return Err(corrupt("blocks are not rooted in a current note snapshot"));
    }
    if db.prepare("SELECT 1 FROM spans s JOIN revisions r ON r.id=s.revision_id JOIN objects o ON o.id=r.object_id WHERE o.kind<>'block'")?.exists([])? {
        return Err(corrupt("reference spans require a block"));
    }
    let mut stmt = db.prepare("SELECT r.id,r.content,r.metadata FROM revisions r JOIN objects o ON o.id=r.object_id WHERE o.kind='block'")?;
    let mut stored = db.prepare("SELECT start_byte,end_byte,target_id,pinned_revision FROM spans WHERE revision_id=?1 ORDER BY start_byte")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let text: String = row.get(1)?;
        let mut metadata = crate::parse_input(&row.get::<_, String>(2)?)?;
        let refs: Vec<Reference> = serde_json::from_value(
            metadata
                .get_mut("refs")
                .ok_or_else(|| corrupt("missing block reference metadata"))?
                .take(),
        )?;
        let actual = stored
            .query_map([id], Reference::from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if refs != actual {
            return Err(corrupt("reference metadata disagrees with stored spans"));
        }
        let mut end = 0;
        for span in refs {
            if !span.advance(&text, &mut end) {
                return Err(corrupt("invalid UTF-8 reference span"));
            }
        }
    }
    Ok(())
}

fn validate_sources(db: &Connection) -> Result<()> {
    let mut stmt = db.prepare(
        "SELECT s.media_kind,s.identity_key,r.id,r.metadata
         FROM sources s JOIN objects o ON o.id=s.id JOIN revisions r ON r.id=o.current_revision",
    )?;
    let mut assets =
        db.prepare("SELECT digest FROM revision_assets WHERE revision_id=?1 ORDER BY digest")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let media: String = row.get(0)?;
        let key: Option<String> = row.get(1)?;
        let revision: String = row.get(2)?;
        let metadata = crate::parse_input(&row.get::<_, String>(3)?)?;
        let url = match metadata.get("url") {
            None => None,
            Some(Value::String(value)) => Some(value.as_str()),
            _ => return Err(corrupt("invalid source URL")),
        };
        let digests = assets
            .query_map([revision], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        let matched = match crate::anchor::identity(url, &digests)? {
            Some(expected) => key.as_deref() == Some(expected.as_str()),
            None => key
                .as_deref()
                .and_then(|key| key.strip_prefix("local:"))
                .is_some_and(is_uuid_v7),
        };
        if media.trim().is_empty() || !matched {
            return Err(corrupt("invalid source identity"));
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessageSpan {
    start_byte: u64,
    end_byte: u64,
}

fn validate_conversations(db: &Connection) -> Result<()> {
    if db.prepare("SELECT 1 FROM conversations WHERE length(trim(host))=0 OR length(trim(profile))=0 OR length(trim(session_id))=0")?.exists([])? {
        return Err(corrupt("empty conversation origin"));
    }
    let mut stmt = db.prepare(
        "SELECT m.id,c.host,c.profile,c.session_id,m.entry_id,m.selection_key,m.span_json,
         m.parent_key,m.gap,a.entry_id,m.event_time,m.model,r.content
         FROM messages m JOIN conversations c ON c.id=m.conversation_id
         JOIN revisions r ON r.object_id=m.id AND r.version=1
         LEFT JOIN messages a ON a.id=m.ancestor_id",
    )?;
    let mut external = db.prepare(
        "SELECT 1 FROM external_refs WHERE object_id=?1 AND adapter=?2 AND origin_namespace=?3 AND external_id=?4"
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let host: String = row.get(1)?;
        let profile: String = row.get(2)?;
        let session: String = row.get(3)?;
        let entry: String = row.get(4)?;
        let selection: String = row.get(5)?;
        let span: Option<String> = row.get(6)?;
        let parent: Option<String> = row.get(7)?;
        let gap: bool = row.get(8)?;
        let ancestor: Option<String> = row.get(9)?;
        let time: Option<String> = row.get(10)?;
        let model: Option<String> = row.get(11)?;
        let content: String = row.get(12)?;
        if entry.trim().is_empty()
            || content.trim().is_empty()
            || parent
                .as_deref()
                .is_some_and(|s| s.trim().is_empty() || s == entry)
            || model.as_deref().is_some_and(|s| s.trim().is_empty())
            || (!gap && parent != ancestor)
            || (gap && parent.is_none())
        {
            return Err(corrupt("invalid conversation provenance"));
        }
        if let Some(time) = time {
            time::OffsetDateTime::parse(&time, &time::format_description::well_known::Rfc3339)
                .map_err(|_| corrupt("invalid message event time"))?;
        }
        let external_id = match (selection.is_empty(), span) {
            (true, None) => entry,
            (false, Some(span)) if !selection.trim().is_empty() => {
                let span: MessageSpan = serde_json::from_value(crate::parse_input(&span)?)?;
                if span.start_byte >= span.end_byte {
                    return Err(corrupt("invalid message selection span"));
                }
                serde_json::to_string(&[entry, selection])?
            }
            _ => return Err(corrupt("invalid message selection identity")),
        };
        if !external.exists(rusqlite::params![
            id,
            host,
            serde_json::to_string(&[profile, session])?,
            external_id
        ])? {
            return Err(corrupt("message is missing its scoped external identity"));
        }
    }
    Ok(())
}

pub(crate) fn reindex(db: &Connection) -> Result<()> {
    db.execute("DELETE FROM search_fts", [])?;
    index_search(db, None)
}
