use super::{Library, Mirror, Result, bad};
use crate::{CaptureManifest, TransferStatus};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

#[derive(Clone, Copy)]
pub enum HistoryFilter {
    All,
    Pending,
    Delivered,
    Processed,
    Archived,
}

pub struct HistoryRow {
    pub manifest: CaptureManifest,
    pub delivery: TransferStatus,
    pub archived: Option<bool>,
    pub processed: bool,
    pub note_id: Option<String>,
    pub source_created: Option<String>,
    pub source_photo: bool,
}

pub struct HistoryPage {
    pub rows: Vec<HistoryRow>,
    pub next: Option<i64>,
    pub refreshed_at: Option<i64>,
}

// Only a receipt for the selected library can join a local original to a Mac review.
// The projection is already filtered for visibility; a missing capture is not archived.
const REVIEW: &str = "LEFT JOIN delivery_receipts d ON d.capture_id=c.id AND d.origin_device=c.origin_device
    AND d.destination_library=?1 AND d.manifest_digest=c.manifest_digest
    AND d.destination_library=(SELECT id FROM snapshot.library)
 LEFT JOIN snapshot.captures m ON m.id=d.capture_id AND m.origin_device=d.origin_device AND m.manifest_digest=d.manifest_digest
 LEFT JOIN snapshot.objects mo ON mo.id=m.id AND mo.trash_sequence IS NULL
 LEFT JOIN snapshot.revisions mr ON mr.id=mo.current_revision";
const FACTS: &str = "NOT mo.inbox AS archived,
    coalesce(json_extract(mr.metadata,'$.processed_without_target'),0) AS unavailable,
    (SELECT n.id FROM snapshot.relations r JOIN snapshot.objects n ON n.id=r.subject
        WHERE r.target=mo.id AND r.predicate='derived_from' AND r.review_state='accepted'
        AND r.retired_sequence IS NULL AND n.kind='note' AND n.trash_sequence IS NULL
        ORDER BY n.created_sequence DESC LIMIT 1) AS note_id";

impl Library {
    pub fn history_page(
        &self,
        destination: Option<&str>,
        mirror: Option<&Mirror>,
        filter: HistoryFilter,
        before: Option<i64>,
        capture_id: Option<&str>,
    ) -> Result<HistoryPage> {
        // Never attach the mirror to a writable handle, or retain it across pair changes.
        let reader;
        let (db, join, facts) = if let (Some(_), Some(mirror)) = (destination, mirror) {
            reader = Connection::open_with_flags(
                self.conn.path().ok_or_else(bad)?,
                OpenFlags::SQLITE_OPEN_READ_ONLY,
            )?;
            reader.pragma_update(None, "trusted_schema", false)?;
            reader.execute(
                "ATTACH DATABASE ? AS snapshot",
                [mirror.db.path().ok_or_else(bad)?],
            )?;
            (&reader, REVIEW, FACTS)
        } else {
            (
                &self.conn,
                "",
                "NULL AS archived, 0 AS unavailable, NULL AS note_id",
            )
        };
        let tx = db.unchecked_transaction()?;
        let refreshed_at = if join.is_empty() {
            None
        } else {
            tx.query_row("SELECT at_ms FROM snapshot.mirror_refresh WHERE (SELECT id FROM snapshot.library)=?1", [destination], |r| r.get(0)).optional()?
        };
        let matches = match filter {
            HistoryFilter::All => "1",
            HistoryFilter::Pending => "state='pending'",
            HistoryFilter::Delivered => "state='delivered'",
            HistoryFilter::Processed => "note_id IS NOT NULL OR unavailable",
            HistoryFilter::Archived => "archived",
        };
        let key = if capture_id.is_some() {
            "o.id=?3"
        } else {
            "o.created_sequence < ?2"
        };
        let sql = format!("WITH history AS (
            SELECT o.created_sequence seq, c.id, c.origin_device, c.captured_at, c.payload_version,
                c.metadata, q.state, q.error_code, q.destination_library, {facts}
            FROM objects o JOIN captures c ON c.id=o.id JOIN outbox q ON q.capture_id=c.id {join}
            WHERE {key} AND o.trash_sequence IS NULL
        ), page AS (SELECT * FROM history WHERE {matches} ORDER BY seq DESC LIMIT 51)
        SELECT p.seq,p.id,p.origin_device,p.captured_at,p.payload_version,p.metadata,p.state,
            (p.error_code IS NOT NULL AND p.error_code <> 'sending') OR coalesce(p.destination_library<>?1,0),
            p.archived,p.note_id,p.unavailable,s.captured_at,
            EXISTS(SELECT 1 FROM capture_assets WHERE capture_id=s.id AND role='photo'),
            (SELECT json_group_array(json_object('position',ca.position,'role',ca.role,'media_type',ca.media_type,
                'size_bytes',a.size_bytes,'digest',a.digest) ORDER BY ca.position)
             FROM capture_assets ca JOIN assets a ON a.digest=ca.digest WHERE ca.capture_id=p.id)
        FROM page p LEFT JOIN captures s ON s.id=json_extract(p.metadata,'$.derived_from') AND s.origin_device=p.origin_device
        ORDER BY p.seq DESC");
        let mut stmt = tx.prepare(&sql)?;
        let mut query = if let Some(id) = capture_id {
            stmt.query(params![destination, None::<i64>, id])?
        } else {
            stmt.query(params![destination, before.unwrap_or(i64::MAX)])?
        };
        let mut rows = Vec::new();
        let mut cursor = None;
        while let Some(row) = query.next()? {
            if rows.len() == 50 {
                return Ok(HistoryPage {
                    rows,
                    next: cursor,
                    refreshed_at,
                });
            }
            cursor = Some(row.get(0)?);
            let note_id: Option<String> = row.get(9)?;
            rows.push(HistoryRow {
                manifest: CaptureManifest {
                    id: row.get(1)?,
                    origin_device: row.get(2)?,
                    captured_at: row.get(3)?,
                    payload_version: row.get(4)?,
                    metadata: serde_json::from_str(&row.get::<_, String>(5)?)?,
                    assets: serde_json::from_str(&row.get::<_, String>(13)?)?,
                },
                delivery: if row.get::<_, String>(6)? == "delivered" {
                    TransferStatus::Delivered
                } else if row.get(7)? {
                    TransferStatus::Attention
                } else {
                    TransferStatus::Pending
                },
                archived: row.get(8)?,
                processed: note_id.is_some() || row.get::<_, bool>(10)?,
                note_id,
                source_created: row.get(11)?,
                source_photo: row.get(12)?,
            });
        }
        Ok(HistoryPage {
            rows,
            next: None,
            refreshed_at,
        })
    }

    pub fn recent_reading(&self, origin: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row(
            "SELECT json_extract(c.metadata,'$.reading_context') FROM objects o JOIN captures c ON c.id=o.id
             WHERE o.inbox=1 AND o.trash_sequence IS NULL AND c.origin_device=?1 AND
             (trim(json_extract(c.metadata,'$.reading_context.title'))<>'' OR trim(json_extract(c.metadata,'$.reading_context.chapter'))<>'')
             ORDER BY o.created_sequence DESC LIMIT 1", [origin], |r| r.get(0),
        ).optional()?)
    }
}
