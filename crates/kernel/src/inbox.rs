use std::{io, path::Path};

use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    Error, Library, Result, assets, document,
    knowledge::{Write, invalid, uid},
    outbox::read_manifest,
    relation,
};

pub struct InboxItem {
    pub id: String,
    pub title: String,
    pub text: String,
    pub extracted: String,
    pub passage: Option<String>,
    pub kind: String,
    pub created: String,
}

impl Library {
    pub fn inbox_page(&self, archived: bool, offset: u32) -> Result<Vec<InboxItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.id,c.origin_device,c.captured_at,c.payload_version,c.metadata
             FROM objects o JOIN captures c ON c.id=o.id
             WHERE o.inbox=?1 AND o.trash_sequence IS NULL
             ORDER BY o.created_sequence DESC, c.id DESC LIMIT 50 OFFSET ?2",
        )?;
        let mut rows = stmt.query(params![!archived, offset])?;
        let mut items = Vec::new();
        while let Some(row) = rows.next()? {
            let capture = read_manifest(&self.conn, row)?;
            // An image anywhere in a mixed capture makes text recognition available.
            let kind = if capture
                .assets
                .iter()
                .any(|a| a.media_type.starts_with("image/"))
            {
                "image"
            } else if capture
                .assets
                .iter()
                .any(|a| a.media_type.starts_with("audio/"))
            {
                "audio"
            } else {
                "text"
            };
            let metadata = &capture.metadata;
            let passage = if let Some(source) = metadata.get("passage") {
                let original = self.conn.query_row(
                    "SELECT r.title,r.version,o.kind FROM revisions r JOIN objects o ON o.id=r.object_id
                     WHERE r.object_id=?1 AND r.id=?2 AND o.trash_sequence IS NULL
                     AND NOT EXISTS(SELECT 1 FROM hidden_objects WHERE id=o.id)",
                    params![source["object_id"].as_str(),source["revision_id"].as_str()],
                    |r| Ok((r.get::<_,Option<String>>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?))
                ).optional()?;
                let label = match original {
                    Some((title, version, kind))
                        if source["library_id"] == self.id()?
                            && crate::mirror::matches_passage(&self.conn, source, &kind)? =>
                    {
                        format!(
                            "{} · Revision {version}",
                            title.as_deref().unwrap_or("Original")
                        )
                    }
                    _ => "Original unavailable".to_string(),
                };
                Some(format!(
                    "{}\n{} · {}",
                    source["quote"].as_str().unwrap_or_default(),
                    label,
                    source["locator"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| source["anchor"].as_str().unwrap_or_default())
                ))
            } else {
                None
            };
            items.push(InboxItem {
                id: capture.id,
                passage,
                title: metadata["reading_context"]["title"]
                    .as_str()
                    .or_else(|| metadata["url"].as_str())
                    .or_else(|| metadata["comment"].as_str().and_then(|s| s.lines().next()))
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("Untitled capture")
                    .chars()
                    .take(100)
                    .collect(),
                text: metadata["comment"].as_str().unwrap_or_default().into(),
                extracted: metadata["selector"]["quote"]
                    .as_str()
                    .unwrap_or_default()
                    .into(),
                kind: kind.into(),
                created: capture.captured_at,
            });
        }
        Ok(items)
    }

    pub fn inbox_media(&self, id: &str) -> Result<Vec<(String, String)>> {
        self.read_capture(id)?
            .assets
            .iter()
            .filter(|asset| {
                asset.media_type.starts_with("image/") || asset.media_type.starts_with("audio/")
            })
            .map(|asset| {
                let path = verified_path(&self.root, asset).ok_or_else(|| {
                    Error::Corrupt("Missing or damaged capture attachment".into())
                })?;
                Ok((asset.media_type.clone(), path))
            })
            .collect()
    }

    pub fn inbox_process(
        &mut self,
        id: &str,
        text: &str,
        title: &str,
        note_id: Option<&str>,
        source_id: Option<&str>,
    ) -> Result<String> {
        let result = self.operate(
            "inbox_process",
            json!({
                "client_id":"Desktop inbox", "request_id":uid(),
                "capture_id":id, "text":text, "title":title,
                "note_id":note_id, "source_id":source_id,
            }),
        )?;
        Ok(crate::knowledge::field(&result, "id")?.into())
    }
}

fn verified_path(root: &Path, asset: &crate::Asset) -> Option<String> {
    assets::check_digest(&asset.digest).ok()?;
    let directory = root.join("assets");
    assets::require_dir(&directory).ok()?;
    let path = directory.join(&asset.digest);
    assets::copy_verified(
        assets::open_regular(&path).ok()?,
        io::sink(),
        &asset.digest,
        asset.size_bytes,
    )
    .ok()?;
    path.into_os_string().into_string().ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Process {
    capture_id: String,
    text: String,
    title: String,
    note_id: Option<String>,
    source_id: Option<String>,
}

pub(crate) fn process(w: &Write<'_>, input: Value) -> Result<Value> {
    let input: Process = serde_json::from_value(input)?;
    if !w.human || input.text.trim().is_empty() {
        return Err(invalid(
            "inbox processing requires a human and nonblank note text",
        ));
    }
    if !w.db.query_row(
        "SELECT EXISTS(SELECT 1 FROM captures c JOIN objects o ON o.id=c.id
         WHERE c.id=?1 AND o.trash_sequence IS NULL)",
        [&input.capture_id],
        |row| row.get::<_, bool>(0),
    )? {
        return Err(Error::NotFound("capture not found".into()));
    }
    let note = match input.note_id {
        Some(id) => document::append_note(w, &id, &input.text)?,
        None => document::create(
            w,
            json!({
                "kind":"note", "title":Some(&input.title).filter(|title| !title.trim().is_empty()),
                "text":input.text,
            }),
        )?,
    };
    let subject = crate::knowledge::field(&note, "id")?;
    relation::relate(
        w,
        json!({"subject":subject,"predicate":"derived_from","target":input.capture_id}),
    )?;
    if let Some(source) = input.source_id {
        if !w.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM objects WHERE id=?1 AND kind='source' AND trash_sequence IS NULL)",
            [&source], |row| row.get::<_, bool>(0),
        )? {
            return Err(Error::NotFound("source not found".into()));
        }
        relation::relate(
            w,
            json!({"subject":subject,"predicate":"derived_from","target":source}),
        )?;
    }
    Ok(note)
}
