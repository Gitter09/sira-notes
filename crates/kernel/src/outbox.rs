use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    Asset, CaptureManifest, Error, Library, Result, assets, capture::is_uuid_v7,
    knowledge::index_search,
};

pub struct PendingPage {
    pub ids: Vec<String>,
    pub next: Option<i64>,
    pub through: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveResult {
    pub id: String,
    pub version: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub origin_device: String,
    pub capture_id: String,
    pub destination_library: String,
    pub manifest_digest: String,
    pub committed_sequence: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferStatus {
    Pending,
    Delivered,
    Attention,
}

impl Library {
    pub fn save_capture(
        &mut self,
        manifest: &CaptureManifest,
        staged_files: &[PathBuf],
        request_id: &str,
    ) -> Result<SaveResult> {
        self.save_capture_impl(manifest, staged_files, request_id, false)
    }

    pub fn save_staged_capture(
        &mut self,
        manifest: &CaptureManifest,
        staged_files: &[PathBuf],
        request_id: &str,
    ) -> Result<SaveResult> {
        self.save_capture_impl(manifest, staged_files, request_id, true)
    }

    fn save_capture_impl(
        &mut self,
        manifest: &CaptureManifest,
        staged_files: &[PathBuf],
        request_id: &str,
        staging_only: bool,
    ) -> Result<SaveResult> {
        validate_request(request_id)?;
        let manifest_digest = manifest.digest()?;
        let digest = command_digest(("save_capture", &manifest_digest))?;
        let client = self.id()?;
        // A replay may have no staging files left. Recheck under the write lock
        // after installation to cover a writer that committed in the meantime.
        if let Some(result) = request(&self.conn, &client, request_id, &digest)? {
            return Ok(result);
        }
        install_assets(&self.root, manifest, staged_files, staging_only)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(result) = request(&tx, &client, request_id, &digest)? {
            return Ok(result);
        }
        insert_capture(&tx, manifest, &manifest_digest, "save_capture")?;
        tx.execute(
            "INSERT INTO outbox(capture_id, state, frozen, destination_library) VALUES (?1, 'pending', 0, ?2)",
            params![manifest.id, manifest.metadata["passage"]["library_id"].as_str()],
        )?;
        actor(&tx, &client)?;
        let result = SaveResult {
            id: manifest.id.clone(),
            version: 1,
        };
        save_request(&tx, &client, request_id, &digest, &result)?;
        tx.commit()?;
        Ok(result)
    }

    pub fn correct_capture(
        &mut self,
        expected: &CaptureManifest,
        replacement: &serde_json::Value,
        request_id: &str,
    ) -> Result<SaveResult> {
        validate_request(request_id)?;
        let before = expected.digest()?;
        let digest = command_digest(("correct_capture", &before, replacement))?;
        let client = self.id()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(result) = request(&tx, &client, request_id, &digest)? {
            return Ok(result);
        }
        let (version, frozen, stored): (i64, bool, String) = tx.query_row(
            "SELECT o.version, q.frozen OR q.state <> 'pending' OR q.attempts > 0, c.manifest_digest
             FROM outbox q JOIN captures c ON c.id=q.capture_id JOIN objects o ON o.id=c.id
             WHERE c.id=?1 AND o.inbox=1 AND o.trash_sequence IS NULL",
            [&expected.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ).optional()?.ok_or_else(|| Error::NotFound("local capture not found".into()))?;
        if stored != before {
            return Err(Error::Conflict(
                "capture changed; reopen it before correcting".into(),
            ));
        }
        let fields = replacement
            .as_object()
            .ok_or_else(|| Error::Invalid("expected correction fields".into()))?;
        if fields
            .keys()
            .any(|key| !matches!(key.as_str(), "comment" | "url" | "reading_context"))
        {
            return Err(Error::Invalid(
                "only text, URL and reading context can be corrected".into(),
            ));
        }
        let mut updated = expected.clone();
        for key in ["comment", "url", "reading_context"] {
            if let Some(value) = fields.get(key) {
                updated.metadata[key] = value.clone();
            } else if let Some(metadata) = updated.metadata.as_object_mut() {
                metadata.remove(key);
            }
        }
        if updated.metadata == expected.metadata {
            return Err(Error::Invalid("correction is unchanged".into()));
        }
        let result = if frozen {
            updated.id = Uuid::now_v7().to_string();
            updated.captured_at =
                tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| {
                    row.get(0)
                })?;
            updated.assets.clear();
            updated.metadata = replacement.clone();
            if let Some(passage) = expected.metadata.get("passage") {
                updated.metadata["passage"] = passage.clone();
            }
            updated.metadata["derived_from"] = serde_json::json!(expected.id);
            insert_capture(&tx, &updated, &updated.digest()?, "save_capture")?;
            tx.execute(
                "INSERT INTO outbox(capture_id, state, frozen, destination_library) VALUES (?1, 'pending', 0, ?2)",
                params![updated.id,updated.metadata["passage"]["library_id"].as_str()],
            )?;
            SaveResult {
                id: updated.id,
                version: 1,
            }
        } else {
            let id = &expected.id;
            let after = updated.digest()?;
            let next = version
                .checked_add(1)
                .ok_or_else(|| Error::Corrupt("capture version exhausted".into()))?;
            let seq = next_sequence(&tx)?;
            let revision = Uuid::now_v7().to_string();
            tx.execute(
                "INSERT INTO revisions(id, object_id, version, seq, author, format, metadata)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'capture', ?6)",
                params![
                    revision,
                    id,
                    next,
                    seq,
                    client,
                    serde_json::json!({"v":1,"previous_capture":expected.metadata}).to_string()
                ],
            )?;
            tx.execute(
                "UPDATE objects SET current_revision=?2, version=?3 WHERE id=?1",
                params![id, revision, next],
            )?;
            tx.execute(
                "UPDATE captures SET metadata=?2, manifest_digest=?3 WHERE id=?1",
                params![id, updated.metadata.to_string(), after],
            )?;
            tx.execute("DELETE FROM search_fts WHERE object_id=?1", [id])?;
            index_search(&tx, Some(id))?;
            change(
                &tx,
                seq,
                &client,
                "correct_capture",
                id,
                Some(version),
                next,
            )?;
            tx.execute(
                "INSERT INTO change_items(seq, object_id, old_version, new_version) VALUES (?1, ?2, ?3, ?4)",
                params![seq, id, version, next],
            )?;
            SaveResult {
                id: id.clone(),
                version: next,
            }
        };
        save_request(&tx, &client, request_id, &digest, &result)?;
        tx.commit()?;
        Ok(result)
    }

    pub fn existing_receipt(&self, manifest: &CaptureManifest) -> Result<Option<Receipt>> {
        imported(&self.conn, manifest, &manifest.digest()?)
    }

    pub fn claim_transfer(&self, id: &str, destination: &str, manual: bool) -> Result<bool> {
        if !is_uuid_v7(destination) {
            return Err(Error::Invalid("invalid library ID".into()));
        }
        Ok(self.conn.execute(
            "UPDATE outbox SET frozen=1, destination_library=?2, attempts=attempts+1,
             next_attempt=datetime('now','+15 minutes'), error_code='sending'
             WHERE state='pending' AND capture_id=?1 AND (destination_library IS NULL OR destination_library=?2)
             AND NOT EXISTS (SELECT 1 FROM captures WHERE id=?1 AND json_extract(metadata,'$.passage.library_id')<>?2)
             AND (?3 OR error_code IS NULL OR (error_code='sending' AND next_attempt<=datetime('now')))",
            params![id,destination,manual])? == 1)
    }

    pub fn finish_attempt(&self, id: &str, reason: Option<String>) -> Result<()> {
        self.conn.execute("UPDATE outbox SET error_code=?2,next_attempt=NULL WHERE capture_id=?1 AND state='pending' AND error_code='sending'",params![id,reason])?;
        Ok(())
    }

    pub fn transfer_state(&self, id: &str) -> Result<String> {
        Ok(self.conn.query_row(
            "SELECT coalesce(error_code,state) FROM outbox WHERE capture_id=?1",
            [id],
            |r| r.get(0),
        )?)
    }

    pub fn transfer_statuses(
        &self,
        ids: &[String],
        destination: Option<&str>,
    ) -> Result<HashMap<String, TransferStatus>> {
        if ids.len() > 50 {
            return Err(Error::Invalid("at most 50 transfer IDs are allowed".into()));
        }
        if ids.is_empty() {
            return Ok(HashMap::new());
        }

        let mut stmt = self.conn.prepare_cached(
            "SELECT capture_id, state, error_code,
                    coalesce(destination_library != ?2, 0) FROM outbox
             WHERE capture_id IN (SELECT value FROM json_each(?1))",
        )?;
        let rows = stmt.query_map(params![serde_json::to_string(ids)?, destination], |row| {
            let state: String = row.get(1)?;
            let reason: Option<String> = row.get(2)?;
            let status = match (state.as_str(), reason.as_deref()) {
                ("delivered", _) => TransferStatus::Delivered,
                ("pending", None | Some("sending")) if !row.get::<_, bool>(3)? => {
                    TransferStatus::Pending
                }
                _ => TransferStatus::Attention,
            };
            Ok((row.get(0)?, status))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn import_capture(
        &mut self,
        manifest: &CaptureManifest,
        staged_files: &[PathBuf],
    ) -> Result<Receipt> {
        let digest = manifest.digest()?;
        if let Some(receipt) = imported(&self.conn, manifest, &digest)? {
            return Ok(receipt);
        }
        let destination_library = self.id()?;
        if manifest.metadata["passage"]["library_id"]
            .as_str()
            .is_some_and(|id| id != destination_library)
        {
            return Err(Error::Conflict(
                "quoted passage belongs to another library".into(),
            ));
        }
        install_assets(&self.root, manifest, staged_files, false)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(receipt) = imported(&tx, manifest, &digest)? {
            return Ok(receipt);
        }
        let committed_sequence = insert_capture(&tx, manifest, &digest, "import_capture")?;
        let receipt = Receipt {
            origin_device: manifest.origin_device.clone(),
            capture_id: manifest.id.clone(),
            destination_library,
            manifest_digest: digest,
            committed_sequence,
        };
        tx.execute(
            "INSERT INTO receipts(origin_device, capture_id, destination_library, manifest_digest, committed_sequence)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            receipt_params(&receipt),
        )?;
        tx.commit()?;
        Ok(receipt)
    }

    pub fn list_inbox(&self) -> Result<Vec<CaptureManifest>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.id, c.origin_device, c.captured_at, c.payload_version, c.metadata
             FROM objects o JOIN captures c ON c.id = o.id
             WHERE o.inbox = 1 AND o.trash_sequence IS NULL ORDER BY o.created_sequence, c.id",
        )?;
        let mut rows = stmt.query([])?;
        let mut captures = Vec::new();
        while let Some(row) = rows.next()? {
            captures.push(read_manifest(&self.conn, row)?);
        }
        Ok(captures)
    }

    pub fn read_capture(&self, id: &str) -> Result<CaptureManifest> {
        let mut stmt = self.conn.prepare(
            "SELECT id, origin_device, captured_at, payload_version, metadata FROM captures WHERE id = ?1",
        )?;
        let mut rows = stmt.query([id])?;
        let row = rows
            .next()?
            .ok_or_else(|| Error::NotFound("capture not found".into()))?;
        read_manifest(&self.conn, row)
    }

    pub fn file_capture(
        &mut self,
        id: &str,
        expected_version: i64,
        request_id: &str,
    ) -> Result<SaveResult> {
        validate_request(request_id)?;
        let digest = command_digest(("file_capture", id, expected_version.to_string()))?;
        let client = self.id()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(result) = request(&tx, &client, request_id, &digest)? {
            return Ok(result);
        }
        let (current, inbox): (i64, bool) = tx.query_row(
            "SELECT version, inbox FROM objects WHERE id = ?1 AND kind = 'capture' AND trash_sequence IS NULL",
            [id], |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional()?.ok_or_else(|| Error::NotFound("capture not found".into()))?;
        if current != expected_version {
            return Err(Error::Conflict(format!("capture version is {current}")));
        }
        if !inbox {
            return Err(Error::Conflict("capture is already filed".into()));
        }
        let version = set_capture_inbox(&tx, &client, id, current, false)?;
        let result = SaveResult {
            id: id.into(),
            version,
        };
        save_request(&tx, &client, request_id, &digest, &result)?;
        tx.commit()?;
        Ok(result)
    }

    pub fn inbox_archive(&mut self, id: &str, archived: bool) -> Result<()> {
        let client = self.id()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (version, inbox) = tx
            .query_row(
                "SELECT o.version, o.inbox FROM objects o JOIN captures c ON c.id=o.id
             WHERE o.id=?1 AND o.trash_sequence IS NULL",
                [id],
                |row| Ok((row.get(0)?, row.get::<_, bool>(1)?)),
            )
            .optional()?
            .ok_or_else(|| Error::NotFound("capture not found".into()))?;
        if inbox == archived {
            set_capture_inbox(&tx, &client, id, version, !archived)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn pending_transfers(&self, after: i64, through: Option<i64>) -> Result<PendingPage> {
        let through = match through {
            Some(seq) => seq,
            None => self
                .conn
                .query_row("SELECT seq FROM library", [], |r| r.get(0))?,
        };
        let mut stmt = self.conn.prepare(
            "SELECT q.capture_id, o.created_sequence FROM outbox q JOIN objects o ON o.id = q.capture_id
             WHERE q.state = 'pending' AND o.created_sequence > ?1 AND o.created_sequence <= ?2
             ORDER BY o.created_sequence LIMIT 51",
        )?;
        let mut rows = stmt.query(params![after, through])?;
        let mut ids = Vec::new();
        let mut last = after;
        while let Some(row) = rows.next()? {
            if ids.len() == 50 {
                return Ok(PendingPage {
                    ids,
                    next: Some(last),
                    through,
                });
            }
            ids.push(row.get(0)?);
            last = row.get(1)?;
        }
        Ok(PendingPage {
            ids,
            next: None,
            through,
        })
    }

    pub fn assign_destination(&mut self, id: &str, destination: &str) -> Result<()> {
        if !is_uuid_v7(destination) || destination == self.id()? {
            return Err(Error::Invalid("invalid destination library".into()));
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (state, assigned): (String, Option<String>) = tx
            .query_row(
                "SELECT state, destination_library FROM outbox WHERE capture_id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| Error::NotFound("capture not in outbox".into()))?;
        if state == "delivered" {
            let acknowledged: String = tx.query_row(
                "SELECT destination_library FROM delivery_receipts WHERE capture_id = ?1",
                [id],
                |row| row.get(0),
            )?;
            if destination != acknowledged {
                return Err(Error::Conflict("capture is already delivered".into()));
            }
        } else if assigned.as_deref() != Some(destination) {
            if tx.prepare("SELECT 1 FROM captures WHERE id=?1 AND json_extract(metadata,'$.passage.library_id')<>?2")?.exists(params![id,destination])? {
                return Err(Error::Conflict("A quoted passage belongs to a different library. Review the quote and save a separate capture instead.".into()));
            }
            tx.execute(
                "UPDATE outbox SET destination_library = ?2, attempts = 0, next_attempt = NULL, error_code = NULL
                 WHERE capture_id = ?1",
                params![id, destination],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn record_receipt(&mut self, receipt: &Receipt) -> Result<()> {
        if !is_uuid_v7(&receipt.origin_device)
            || !is_uuid_v7(&receipt.capture_id)
            || !is_uuid_v7(&receipt.destination_library)
            || receipt.committed_sequence <= 0
            || receipt.manifest_digest.len() != 64
            || !receipt
                .manifest_digest
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(Error::Invalid("invalid delivery receipt".into()));
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let prior = tx.query_row(
            "SELECT origin_device, capture_id, destination_library, manifest_digest, committed_sequence
             FROM delivery_receipts WHERE origin_device = ?1 AND capture_id = ?2",
            params![receipt.origin_device, receipt.capture_id], read_receipt,
        ).optional()?;
        if let Some(prior) = prior {
            return if &prior == receipt {
                Ok(())
            } else {
                Err(receipt_conflict())
            };
        }
        let (origin, digest, destination, state): (String, String, Option<String>, String) = tx
            .query_row(
                "SELECT c.origin_device, c.manifest_digest, q.destination_library, q.state
             FROM outbox q JOIN captures c ON c.id = q.capture_id WHERE q.capture_id = ?1",
                [&receipt.capture_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?
            .ok_or_else(|| Error::NotFound("capture not in outbox".into()))?;
        if state != "pending"
            || origin != receipt.origin_device
            || digest != receipt.manifest_digest
            || destination.as_deref() != Some(receipt.destination_library.as_str())
        {
            return Err(receipt_conflict());
        }
        tx.execute(
            "INSERT INTO delivery_receipts(origin_device, capture_id, destination_library, manifest_digest, committed_sequence)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            receipt_params(receipt),
        )?;
        tx.execute(
            "UPDATE outbox SET state = 'delivered', next_attempt = NULL, error_code = NULL WHERE capture_id = ?1",
            [&receipt.capture_id],
        )?;
        tx.commit()?;
        Ok(())
    }
}

fn validate_request(id: &str) -> Result<()> {
    if id.trim().is_empty() || id.chars().any(char::is_control) {
        return Err(Error::Invalid("invalid request ID".into()));
    }
    Ok(())
}

fn command_digest(command: impl Serialize) -> Result<String> {
    Ok(hex::encode(Sha256::digest(
        serde_json_canonicalizer::to_vec(&command)?,
    )))
}

fn request(conn: &Connection, client: &str, id: &str, digest: &str) -> Result<Option<SaveResult>> {
    let row = conn.query_row(
        "SELECT payload_digest, result_id, result_version FROM requests WHERE client_id = ?1 AND request_id = ?2",
        params![client, id], |row| Ok((row.get::<_, String>(0)?, SaveResult { id: row.get(1)?, version: row.get(2)? })),
    ).optional()?;
    match row {
        Some((existing, result)) if existing == digest => Ok(Some(result)),
        Some(_) => Err(Error::Conflict(
            "request ID already used for a different payload".into(),
        )),
        None => Ok(None),
    }
}

fn save_request(
    conn: &Connection,
    client: &str,
    id: &str,
    digest: &str,
    result: &SaveResult,
) -> Result<()> {
    conn.execute(
        "INSERT INTO requests(client_id, request_id, payload_digest, result_id, result_version) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![client, id, digest, result.id, result.version],
    )?;
    Ok(())
}

fn install_assets(
    root: &Path,
    manifest: &CaptureManifest,
    files: &[PathBuf],
    staging_only: bool,
) -> Result<()> {
    if manifest.assets.len() != files.len() {
        return Err(Error::Invalid(
            "attachment count does not match manifest".into(),
        ));
    }
    let mut staging = None;
    for (asset, source) in manifest.assets.iter().zip(files) {
        if staging_only {
            let file = assets::open_staged(root, &mut staging, source)?;
            assets::install_from_file(root, file, asset)?;
        } else {
            assets::install(root, source, asset)?;
        }
    }
    Ok(())
}

fn next_sequence(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "UPDATE library SET seq = seq + 1 RETURNING seq",
        [],
        |row| row.get(0),
    )?)
}

fn actor(conn: &Connection, id: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO actors(id, kind, display_label) VALUES (?1, 'integration', 'Capture device')
         ON CONFLICT(id) DO NOTHING",
        [id],
    )?;
    Ok(())
}

fn insert_revision(
    conn: &Connection,
    revision: &str,
    id: &str,
    version: i64,
    seq: i64,
    author: &str,
) -> Result<()> {
    conn.execute(
        "INSERT INTO revisions(id, object_id, version, seq, author, format, metadata)
         VALUES (?1, ?2, ?3, ?4, ?5, 'capture', '{\"v\":1}')",
        params![revision, id, version, seq, author],
    )?;
    Ok(())
}

fn change(
    conn: &Connection,
    seq: i64,
    actor: &str,
    operation: &str,
    id: &str,
    old: Option<i64>,
    new: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO changes(seq, actor, recorded_at, operation, object_id, old_version, new_version)
         VALUES (?1, ?2, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), ?3, ?4, ?5, ?6)",
        params![seq, actor, operation, id, old, new],
    )?;
    Ok(())
}

fn set_capture_inbox(
    db: &Connection,
    client: &str,
    id: &str,
    current: i64,
    inbox: bool,
) -> Result<i64> {
    let version = current
        .checked_add(1)
        .ok_or_else(|| Error::Corrupt("capture version exhausted".into()))?;
    let seq = next_sequence(db)?;
    actor(db, client)?;
    let revision = Uuid::now_v7().to_string();
    insert_revision(db, &revision, id, version, seq, client)?;
    db.execute(
        "UPDATE objects SET current_revision=?2, version=?3, inbox=?4 WHERE id=?1",
        params![id, revision, version, inbox],
    )?;
    let op = if inbox {
        "restore_capture"
    } else {
        "file_capture"
    };
    change(db, seq, client, op, id, Some(current), version)?;
    Ok(version)
}

fn insert_capture(
    conn: &Connection,
    manifest: &CaptureManifest,
    digest: &str,
    operation: &str,
) -> Result<i64> {
    let id = &manifest.id;
    let origin = &manifest.origin_device;
    if conn
        .query_row("SELECT 1 FROM objects WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .is_some()
    {
        return Err(Error::Conflict("capture ID already exists".into()));
    }
    let seq = next_sequence(conn)?;
    let revision = Uuid::now_v7().to_string();
    actor(conn, origin)?;
    conn.execute(
        "INSERT INTO objects(id, kind, current_revision, version, created_sequence, inbox)
         VALUES (?1, 'capture', ?2, 1, ?3, 1)",
        params![id, revision, seq],
    )?;
    insert_revision(conn, &revision, id, 1, seq, origin)?;
    conn.execute(
        "INSERT INTO captures(id, origin_device, captured_at, payload_version, manifest_digest, metadata)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, origin, manifest.captured_at, manifest.payload_version, digest, serde_json::to_string(&manifest.metadata)?],
    )?;
    for asset in &manifest.assets {
        conn.execute(
            "INSERT INTO assets(digest, size_bytes, media_type) VALUES (?1, ?2, ?3) ON CONFLICT(digest) DO NOTHING",
            params![asset.digest, asset.size_bytes, asset.media_type],
        )?;
        let size: u64 = conn.query_row(
            "SELECT size_bytes FROM assets WHERE digest = ?1",
            [&asset.digest],
            |row| row.get(0),
        )?;
        if size != asset.size_bytes {
            return Err(Error::Corrupt(
                "stored asset size disagrees with manifest".into(),
            ));
        }
        // The portable manifest owns the declared media type, even when two
        // captures use the same underlying bytes with different declarations.
        conn.execute(
            "INSERT INTO capture_assets(capture_id, position, role, digest, media_type) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, asset.position, asset.role, asset.digest, asset.media_type],
        )?;
    }
    index_search(conn, Some(id))?;
    change(conn, seq, origin, operation, id, None, 1)?;
    Ok(seq)
}

pub(crate) fn read_manifest(conn: &Connection, row: &rusqlite::Row<'_>) -> Result<CaptureManifest> {
    let id: String = row.get(0)?;
    let mut stmt = conn.prepare_cached(
        "SELECT ca.position, ca.role, ca.media_type, a.size_bytes, a.digest
         FROM capture_assets ca JOIN assets a ON a.digest = ca.digest
         WHERE ca.capture_id = ?1 ORDER BY ca.position",
    )?;
    let assets = stmt
        .query_map([&id], |row| {
            Ok(Asset {
                position: row.get(0)?,
                role: row.get(1)?,
                media_type: row.get(2)?,
                size_bytes: row.get(3)?,
                digest: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let metadata: String = row.get(4)?;
    Ok(CaptureManifest {
        id,
        origin_device: row.get(1)?,
        captured_at: row.get(2)?,
        payload_version: row.get(3)?,
        metadata: serde_json::from_str(&metadata)
            .map_err(|_| Error::Corrupt("invalid stored capture metadata".into()))?,
        assets,
    })
}

fn read_receipt(row: &rusqlite::Row<'_>) -> rusqlite::Result<Receipt> {
    Ok(Receipt {
        origin_device: row.get(0)?,
        capture_id: row.get(1)?,
        destination_library: row.get(2)?,
        manifest_digest: row.get(3)?,
        committed_sequence: row.get(4)?,
    })
}

fn receipt_params(receipt: &Receipt) -> impl rusqlite::Params + '_ {
    (
        &receipt.origin_device,
        &receipt.capture_id,
        &receipt.destination_library,
        &receipt.manifest_digest,
        receipt.committed_sequence,
    )
}

fn receipt_conflict() -> Error {
    Error::Conflict("receipt does not match the capture and its assigned destination".into())
}

fn imported(
    conn: &Connection,
    manifest: &CaptureManifest,
    digest: &str,
) -> Result<Option<Receipt>> {
    let receipt = conn.query_row(
        "SELECT origin_device, capture_id, destination_library, manifest_digest, committed_sequence
         FROM receipts WHERE origin_device = ?1 AND capture_id = ?2",
        params![manifest.origin_device, manifest.id], read_receipt,
    ).optional()?;
    if receipt
        .as_ref()
        .is_some_and(|prior| prior.manifest_digest != digest)
    {
        return Err(Error::Conflict(
            "capture ID already imported with a different manifest".into(),
        ));
    }
    Ok(receipt)
}

#[cfg(all(test, unix))]
mod tests {
    use std::{fs, os::unix::fs::symlink};

    use super::*;

    fn capture() -> CaptureManifest {
        CaptureManifest {
            payload_version: 1,
            id: Uuid::now_v7().to_string(),
            origin_device: Uuid::now_v7().to_string(),
            captured_at: "2026-01-01T00:00:00Z".into(),
            metadata: serde_json::json!({}),
            assets: vec![Asset {
                position: 0,
                role: "attachment".into(),
                media_type: "text/plain".into(),
                size_bytes: 4,
                digest: hex::encode(Sha256::digest(b"note")),
            }],
        }
    }

    #[test]
    fn transfer_statuses_reports_outbox_states_for_requested_ids() {
        let temp = tempfile::tempdir().unwrap();
        let mut library = Library::init(temp.path().join("local")).unwrap();
        let mut receiver = Library::init(temp.path().join("receiver")).unwrap();
        let destination = receiver.id().unwrap();
        let mut save = |request_id: &str| {
            let mut manifest = capture();
            manifest.assets.clear();
            manifest.metadata = serde_json::json!({"comment": "offline note"});
            library.save_capture(&manifest, &[], request_id).unwrap();
            manifest
        };
        let pending = save("pending").id;
        let sending = save("sending").id;
        let attention = save("attention").id;
        let delivered = save("delivered");
        let unrelated = save("unrelated").id;
        let missing = Uuid::now_v7().to_string();

        for id in [&sending, &attention, &delivered.id] {
            assert!(library.claim_transfer(id, &destination, false).unwrap());
        }
        library
            .finish_attempt(&attention, Some("delivered".into()))
            .unwrap();
        let receipt = receiver.import_capture(&delivered, &[]).unwrap();
        library.record_receipt(&receipt).unwrap();

        let mut ids = vec![
            pending.clone(),
            sending.clone(),
            attention.clone(),
            delivered.id.clone(),
        ];
        ids.resize(50, missing);
        assert_eq!(
            library.transfer_statuses(&ids, Some(&destination)).unwrap(),
            HashMap::from([
                (pending, TransferStatus::Pending),
                (sending, TransferStatus::Pending),
                (attention, TransferStatus::Attention),
                (delivered.id, TransferStatus::Delivered),
            ]),
        );
        let other = Uuid::now_v7().to_string();
        let changed = library.transfer_statuses(&ids, Some(&other)).unwrap();
        assert_eq!(changed[&ids[1]], TransferStatus::Attention);
        assert_eq!(changed[&ids[3]], TransferStatus::Delivered);
        ids.push(unrelated);
        assert!(matches!(
            library.transfer_statuses(&ids, None),
            Err(Error::Invalid(_))
        ));
    }

    #[test]
    fn staged_capture_replays_after_staging_is_gone() {
        let temp = tempfile::tempdir().unwrap();
        let mut library = Library::init(temp.path()).unwrap();
        let manifest = capture();
        let staging = library.root.join("staging");
        let source = staging.join("nested/note.txt");
        fs::create_dir(source.parent().unwrap()).unwrap();
        fs::write(&source, b"note").unwrap();

        let saved = library
            .save_staged_capture(&manifest, &[source], "save")
            .unwrap();
        let target = library.root.join("assets").join(&manifest.assets[0].digest);
        assert_eq!(fs::read(target).unwrap(), b"note");
        fs::remove_dir_all(staging).unwrap();
        assert_eq!(
            library.save_staged_capture(&manifest, &[], "save").unwrap(),
            saved
        );
    }

    #[test]
    fn staged_capture_rejects_paths_outside_and_symlinks_at_every_level() {
        let temp = tempfile::tempdir().unwrap();
        let mut library = Library::init(temp.path().join("library")).unwrap();
        let outside = temp.path().canonicalize().unwrap().join("outside");
        fs::create_dir(&outside).unwrap();
        let file = outside.join("note.txt");
        fs::write(&file, b"note").unwrap();
        let staging = library.root.join("staging");
        fs::write(library.root.join("note.txt"), b"note").unwrap();
        fs::create_dir(staging.join("directory")).unwrap();
        symlink(&file, staging.join("link")).unwrap();
        symlink(&outside, staging.join("nested")).unwrap();

        let manifest = capture();
        for source in [
            file,
            staging.join("../note.txt"),
            staging.join("directory"),
            staging.join("link"),
            staging.join("nested/note.txt"),
        ] {
            assert!(matches!(
                library.save_staged_capture(&manifest, &[source], "save"),
                Err(Error::Invalid(_))
            ));
        }

        fs::remove_dir_all(&staging).unwrap();
        symlink(outside, &staging).unwrap();
        assert!(matches!(
            library.save_staged_capture(&manifest, &[staging.join("note.txt")], "save"),
            Err(Error::Invalid(_))
        ));
    }
}
