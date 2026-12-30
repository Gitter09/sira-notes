use super::Mirror;
use crate::{Error, Result, knowledge::invalid, query};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

const PASSAGES: u32 = 20;

pub struct ShelfPage {
    pub rows: Vec<ShelfRow>,
    pub next: Option<String>,
    pub refreshed_at: Option<i64>,
    pub restarted: bool,
}

pub struct ShelfRow {
    pub id: String,
    pub revision: String,
    pub kind: String,
    pub title: String,
    pub snippet: String,
    pub offset: u32,
}

pub struct ReadingPage {
    pub title: String,
    pub revision: String,
    pub kind: String,
    pub passages: Vec<ReadingPassage>,
    pub focus: u32,
    pub previous: Option<u32>,
    pub next: Option<u32>,
}

pub struct ReadingPassage {
    pub anchor: String,
    pub text: String,
    pub locator: String,
    pub digest: Option<String>,
}

// Read and locate passages in the same order and visibility scope. A note's
// block revisions are pinned in its metadata; a conversation is pinned by seq.
const BLOCKS: &str = "SELECT o.id,r.content,'' AS locator,b.key AS position
    FROM revisions n JOIN json_each(n.metadata,'$.blocks') b
    JOIN public o ON o.id=json_extract(b.value,'$.id')
    JOIN revisions r ON r.id=json_extract(b.value,'$.revision_id') AND r.object_id=o.id
    WHERE n.id=?1";
const MESSAGES: &str = "SELECT m.id,r.content,m.role AS locator,o.created_sequence AS position
    FROM messages m JOIN public o ON o.id=m.id JOIN revisions c ON c.id=?1
    JOIN revisions r ON r.object_id=o.id AND r.id=(SELECT v.id FROM revisions v
        WHERE v.object_id=o.id AND v.seq<=c.seq ORDER BY v.version DESC LIMIT 1)
    WHERE m.conversation_id=c.object_id AND o.created_sequence<=c.seq";

impl Mirror {
    pub fn shelf(&self, text: &str, kind: Option<&str>, cursor: Option<&str>) -> Result<ShelfPage> {
        self.collection_shelf(text, kind, cursor, None)
    }

    pub fn collection_shelf(
        &self,
        text: &str,
        kind: Option<&str>,
        cursor: Option<&str>,
        collection_id: Option<&str>,
    ) -> Result<ShelfPage> {
        let tx = self.db.unchecked_transaction()?;
        if text.len() > 4096 || kind.is_some_and(|k| k.len() > 64) {
            return Err(invalid("shelf query too long"));
        }
        let mut input = json!({"text":text.trim(),"kind":kind,"collection_id":collection_id});
        if let Some(cursor) = cursor {
            input["cursor"] = json!(cursor);
        }
        let (mut result, restarted) = match query::search::shelf(&tx, input) {
            Err(Error::StaleCursor) => (
                query::search::shelf(
                    &tx,
                    json!({"text":text.trim(),"kind":kind,"collection_id":collection_id}),
                )?,
                true,
            ),
            other => (other?, false),
        };
        let items = result["items"].as_array_mut().ok_or_else(super::bad)?;
        let rows = items
            .iter_mut()
            .map(|item| {
                let id = take_string(item, "id")?;
                let revision = take_string(item, "revision_id")?;
                let kind = take_string(item, "kind")?;
                let offset = serde_json::from_value(item["offset"].take())?;
                Ok(ShelfRow {
                    id,
                    revision,
                    offset,
                    title: take_string(item, "title")
                        .unwrap_or_else(|_| default_title(&kind).into()),
                    kind,
                    snippet: take_string(item, "snippet")?,
                })
            })
            .collect::<Result<_>>()?;
        let refreshed_at = tx
            .query_row("SELECT at_ms FROM mirror_refresh", [], |r| r.get(0))
            .optional()?;
        Ok(ShelfPage {
            rows,
            next: result["next_cursor"].as_str().map(str::to_owned),
            refreshed_at,
            restarted,
        })
    }

    pub fn read_page(&self, id: &str, revision: Option<&str>, offset: u32) -> Result<ReadingPage> {
        if id.trim().is_empty()
            || id.len() > 128
            || revision.is_some_and(|r| r.trim().is_empty() || r.len() > 128)
        {
            return Err(invalid("invalid reader identifier"));
        }
        let tx = self.db.unchecked_transaction()?;
        let (id, revision, kind, title, content, metadata): (String, String, String, Option<String>, Option<String>, String) = tx.query_row(
            &format!("{} SELECT o.id,r.id,o.kind,r.title,r.content,
                CASE WHEN o.kind IN ('note','board','conversation') THEN '{{}}'
                     WHEN o.kind<>'capture' THEN r.metadata
                     WHEN r.id=o.current_revision THEN cap.metadata
                     ELSE (SELECT json_extract(v.metadata,'$.previous_capture') FROM revisions v
                           WHERE v.object_id=o.id AND v.version=r.version+1) END
                FROM public o JOIN revisions r ON r.object_id=o.id AND r.id=coalesce(?2,o.current_revision)
                LEFT JOIN captures cap ON cap.id=o.id
                WHERE o.id=CASE WHEN ?2 IS NULL THEN (SELECT live_id FROM canonical WHERE id=?1) ELSE ?1 END",
                query::VISIBILITY), params![id, revision], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
                },
        ).optional()?.ok_or_else(|| Error::NotFound("object or revision not found".into()))?;
        let metadata: Value = serde_json::from_str(&metadata).map_err(|_| super::bad())?;
        let title = title
            .or_else(|| {
                metadata["reading_context"]["title"]
                    .as_str()
                    .map(str::to_owned)
            })
            .or_else(|| metadata["url"].as_str().map(str::to_owned))
            .unwrap_or_else(|| default_title(&kind).into());
        // A search hit selects a passage within a normal page, not a new page boundary.
        let focus = offset % PASSAGES;
        let offset = offset - focus;
        let mut passages = if let Some(sql) = passage_query(&kind) {
            collect(
                &tx,
                &format!(
                    "{} SELECT id,content,locator,NULL FROM ({sql})
                ORDER BY position,id LIMIT ?2 OFFSET ?3",
                    query::VISIBILITY
                ),
                &revision,
                offset,
            )?
        } else if kind == "board" {
            collect(&tx, &format!("{} SELECT json_extract(p.value,'$.id'),
                CASE WHEN o.id IS NULL THEN 'Unavailable item' ELSE coalesce(r.title,o.kind) END,
                printf('(%g, %g)',json_extract(p.value,'$.x'),json_extract(p.value,'$.y')),NULL
                FROM revisions b JOIN json_each(b.metadata,'$.placements') p
                LEFT JOIN canonical c ON c.id=json_extract(p.value,'$.object_id')
                    AND NOT EXISTS (SELECT 1 FROM hidden_objects h WHERE h.id=c.id)
                LEFT JOIN public o ON o.id=c.live_id LEFT JOIN revisions r ON r.id=o.current_revision
                WHERE b.id=?1 ORDER BY p.key LIMIT ?2 OFFSET ?3", query::VISIBILITY), &revision, offset)?
        } else {
            media(&tx, &id, &revision, &kind, content, &metadata, offset)?
        };
        let next = if passages.len() > PASSAGES as usize {
            passages.truncate(PASSAGES as usize);
            Some(
                offset
                    .checked_add(PASSAGES)
                    .ok_or_else(|| invalid("reader offset is too large"))?,
            )
        } else {
            None
        };
        Ok(ReadingPage {
            title,
            revision,
            kind,
            passages,
            focus,
            previous: offset.checked_sub(PASSAGES),
            next,
        })
    }
}

fn take_string(item: &mut Value, field: &str) -> Result<String> {
    match item[field].take() {
        Value::String(s) => Ok(s),
        _ => Err(super::bad()),
    }
}

fn default_title(kind: &str) -> &str {
    match kind {
        "capture" => "Capture",
        "conversation" => "Conversation",
        "excerpt" => "Excerpt",
        "source" => "Source",
        _ => "Untitled",
    }
}

pub(crate) fn matches_passage(db: &Connection, source: &Value, kind: &str) -> Result<bool> {
    let revision = source["revision_id"].as_str().ok_or_else(super::bad)?;
    let anchor = source["anchor"].as_str().ok_or_else(super::bad)?;
    let quote = source["quote"].as_str().ok_or_else(super::bad)?;
    if let Some(sql) = passage_query(kind) {
        return Ok(db
            .prepare(&format!(
                "{} SELECT 1 FROM ({sql}) WHERE id=?2 AND instr(content,?3)>0",
                query::VISIBILITY
            ))?
            .exists(params![revision, anchor, quote])?);
    }
    let id = source["object_id"].as_str().ok_or_else(super::bad)?;
    if anchor != id {
        return Ok(false);
    }
    Ok(db
        .prepare(
            "SELECT 1 FROM revisions r LEFT JOIN captures c ON c.id=r.object_id
        JOIN objects o ON o.id=r.object_id WHERE r.id=?1 AND (
        instr(r.content,?2)>0 OR instr(json_extract(r.metadata,'$.selector.quote'),?2)>0 OR
        (r.id=o.current_revision AND instr(json_extract(c.metadata,'$.comment'),?2)>0))",
        )?
        .exists(params![revision, quote])?)
}

fn passage_query(kind: &str) -> Option<&'static str> {
    match kind {
        "note" => Some(BLOCKS),
        "conversation" => Some(MESSAGES),
        _ => None,
    }
}

fn collect(db: &Connection, sql: &str, id: &str, offset: u32) -> Result<Vec<ReadingPassage>> {
    Ok(db
        .prepare(sql)?
        .query_map(params![id, PASSAGES + 1, offset], |r| {
            Ok(ReadingPassage {
                anchor: r.get(0)?,
                text: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                locator: r.get(2)?,
                digest: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

fn media(
    db: &Connection,
    id: &str,
    revision: &str,
    kind: &str,
    content: Option<String>,
    metadata: &Value,
    offset: u32,
) -> Result<Vec<ReadingPassage>> {
    let mut excerpt = json!({"revision_id":revision});
    if kind == "excerpt" {
        query::locator(db, id, &mut excerpt)?;
    }
    let selector = if kind == "excerpt" {
        &excerpt["selector"]
    } else {
        &metadata["selector"]
    };
    let url = [
        &excerpt["url"],
        &metadata["url"],
        &metadata["reading_context"]["url"],
    ]
    .into_iter()
    .find_map(Value::as_str);
    let location = match selector["kind"].as_str() {
        Some("time") => {
            let clock = |ms: u64| format!("{}:{:02}", ms / 60000, ms / 1000 % 60);
            let mut time = clock(selector["start_ms"].as_u64().ok_or_else(super::bad)?);
            if let Some(end) = selector["end_ms"].as_u64() {
                time.push_str(&format!("–{}", clock(end)));
            }
            time
        }
        Some("pdf") => format!("Page {}", selector["page"]),
        Some("image") => format!(
            "Image region · {}, {} · {} × {}",
            selector["x"], selector["y"], selector["width"], selector["height"]
        ),
        Some("text") => format!("Bytes {}–{}", selector["start_byte"], selector["end_byte"]),
        _ => String::new(),
    };
    let reading = &metadata["reading_context"];
    let locator = [
        url,
        reading["chapter"].as_str(),
        reading["location"].as_str(),
        Some(location.as_str()),
    ]
    .into_iter()
    .flatten()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" · ");
    let quote = selector["quote"].as_str();
    let comment = metadata["comment"].as_str();
    let text = content
        .filter(|s| !s.is_empty())
        .or_else(|| match (comment, quote) {
            (Some(a), Some(b)) => Some(format!("{a}\n\n{b}")),
            (a, b) => a.or(b).map(str::to_owned),
        });
    let header = text.is_some() || !locator.is_empty();
    let mut passages = if kind == "capture" {
        collect(
            db,
            "SELECT digest||':'||position,role,media_type,digest FROM capture_assets
            WHERE capture_id=?1 ORDER BY position LIMIT ?2 OFFSET ?3",
            id,
            offset.saturating_sub(u32::from(header)),
        )?
    } else {
        let asset_revision = if kind == "excerpt" {
            excerpt["source_id"]
                .as_str()
                .and(excerpt["target_revision"].as_str())
        } else {
            Some(revision)
        };
        match asset_revision {
            Some(revision) => collect(
                db,
                "SELECT a.digest,'',a.media_type,a.digest
                FROM revision_assets r JOIN assets a USING(digest)
                WHERE r.revision_id=?1 ORDER BY a.digest LIMIT ?2 OFFSET ?3",
                revision,
                offset.saturating_sub(u32::from(header)),
            )?,
            None => Vec::new(),
        }
    };
    if header && offset == 0 {
        passages.insert(
            0,
            ReadingPassage {
                anchor: id.into(),
                text: text.unwrap_or_default(),
                locator,
                digest: None,
            },
        );
    }
    Ok(passages)
}
