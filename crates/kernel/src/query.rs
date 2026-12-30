use crate::{Error, Result, knowledge::invalid};
use rusqlite::{Connection, OptionalExtension, Params, Row, params};
use serde::Deserialize;
use serde_json::{Value, json};

#[path = "search.rs"]
pub(crate) mod search;
#[path = "traverse.rs"]
mod traverse;

fn cursor(db: &Connection, input: &mut Value) -> Result<(usize, String)> {
    use sha2::{Digest, Sha256};
    let supplied = input.as_object_mut().and_then(|o| o.remove("cursor"));
    let (id, seq): (String, i64) = db.query_row("SELECT id,seq FROM library", [], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    let digest = Sha256::digest(serde_json_canonicalizer::to_vec(&(id, seq, input))?);
    let prefix = format!("{}:", hex::encode(digest));
    let offset = match supplied {
        None => 0,
        Some(v) => v
            .as_str()
            .and_then(|s| s.strip_prefix(&prefix))
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|n| *n <= i64::MAX as usize)
            .ok_or(Error::StaleCursor)?,
    };
    Ok((offset, prefix))
}

const MAX: usize = 100;
pub(crate) const VISIBILITY: &str = "WITH RECURSIVE visible AS (
    SELECT o.* FROM objects o WHERE NOT EXISTS (SELECT 1 FROM hidden_objects h WHERE h.id=o.id)
), public AS (
    SELECT o.* FROM visible o WHERE o.kind!='concept'
    OR (NOT EXISTS (SELECT 1 FROM relations l WHERE l.id=o.id)
    AND NOT EXISTS (SELECT 1 FROM predicates p WHERE p.id=o.id)
    AND NOT EXISTS (SELECT 1 FROM merges WHERE loser=o.id AND undone IS NULL))
) ";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    id: String,
    revision_id: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct History {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Resolve {
    title: Option<String>,
    adapter: Option<String>,
    origin_namespace: Option<String>,
    external_id: Option<String>,
}

pub(crate) fn query(db: &Connection, op: &str, input: Value) -> Result<Value> {
    fn decode<T: serde::de::DeserializeOwned>(input: Value) -> Result<T> {
        serde_json::from_value(input).map_err(|_| invalid("invalid query fields"))
    }
    match op {
        "read" => read(db, decode(input)?),
        "history" => history(db, decode(input)?),
        "search" => search::search(db, input),
        "resolve"
            if input.get("survivor_id").is_some()
                && input.as_object().is_some_and(|o| o.len() == 2) =>
        {
            crate::identity::preview(
                db,
                crate::knowledge::field(&input, "id")?,
                crate::knowledge::field(&input, "survivor_id")?,
            )
        }
        "resolve" => resolve(db, decode(input)?),
        "connections" => traverse::connections(db, input),
        _ => Err(invalid("unknown query")),
    }
}

fn bounded(limit: Option<usize>, default: usize) -> Result<usize> {
    let limit = limit.unwrap_or(default);
    if !(1..=MAX).contains(&limit) {
        return Err(invalid("limit must be between 1 and 100"));
    }
    Ok(limit)
}

fn nonblank(value: &str) -> Result<()> {
    if value.trim().is_empty() {
        return Err(invalid("query identifier or name is blank"));
    }
    Ok(())
}

fn missing() -> Error {
    Error::NotFound("object or revision not found".into())
}

fn stored(input: &str) -> Result<Value> {
    serde_json::from_str(input).map_err(|_| Error::Corrupt("invalid stored query metadata".into()))
}

fn rows<T>(
    db: &Connection,
    sql: &str,
    args: impl Params,
    map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut stmt = db.prepare(sql)?;
    let items = stmt
        .query_map(args, map)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(items)
}

fn page(mut items: Vec<Value>, limit: usize) -> Value {
    let truncated = items.len() > limit;
    items.truncate(limit);
    json!({"items":items,"truncated":truncated})
}

fn require_object(db: &Connection, id: &str, explicit: bool) -> Result<()> {
    nonblank(id)?;
    let scope = if explicit { "visible" } else { "public" };
    let exists: bool = db.query_row(
        &format!("{VISIBILITY} SELECT EXISTS(SELECT 1 FROM {scope} WHERE id=?1)"),
        [id],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(missing());
    }
    Ok(())
}

fn revision(
    db: &Connection,
    id: &str,
    revision: Option<&str>,
    explicit: bool,
) -> Result<Option<Value>> {
    let (scope, kind) = if explicit {
        (
            "visible",
            "CASE WHEN o.kind='concept' AND EXISTS(SELECT 1 FROM relations l WHERE l.id=o.id) THEN 'relation'
                  WHEN o.kind='concept' AND EXISTS(SELECT 1 FROM predicates p WHERE p.id=o.id) THEN 'predicate'
                  ELSE o.kind END",
        )
    } else {
        ("public", "o.kind")
    };
    let row = db.query_row(&format!("{VISIBILITY} SELECT {kind},r.id,r.version,r.seq,r.author,r.title,r.format,r.content,r.metadata,o.inbox,
        a.kind,a.display_label,a.provider,a.model FROM {scope} o
        JOIN revisions r ON r.object_id=o.id AND r.id=COALESCE(?2,o.current_revision)
        JOIN actors a ON a.id=r.author WHERE o.id=?1"), params![id, revision], |r| {
        Ok((json!({"id":id, "kind":r.get::<_,String>(0)?, "revision_id":r.get::<_,String>(1)?,
            "version":r.get::<_,i64>(2)?,"sequence":r.get::<_,i64>(3)?,"author":r.get::<_,String>(4)?,
            "title":r.get::<_,Option<String>>(5)?,"format":r.get::<_,String>(6)?,"content":r.get::<_,Option<String>>(7)?,
            "inbox":r.get::<_,bool>(9)?,"attribution":{"kind":r.get::<_,String>(10)?,"label":r.get::<_,String>(11)?,
            "provider":r.get::<_,Option<String>>(12)?,"model":r.get::<_,Option<String>>(13)?}}), r.get::<_,String>(8)?))
    }).optional()?;
    row.map(|(mut item, metadata)| {
        item["metadata"] = stored(&metadata)?;
        Ok(item)
    })
    .transpose()
}

// A late full parent upgrades an older captured gap only in views that can see it.
// Follow both possible parent choices when checking cycles, since another unsafe
// upgrade may itself fall back to its saved ancestor.
fn ancestry(conversation: &str, sequence: &str) -> String {
    format!(
        ", captured AS (
            SELECT m.id,m.entry_id,m.selection_key,m.parent_key,m.ancestor_id
            FROM messages m JOIN public o ON o.id=m.id
            WHERE m.conversation_id={conversation}
                AND ({sequence} IS NULL OR o.created_sequence<={sequence})
        ), parents AS (
            SELECT m.id,p.id AS immediate,a.id AS saved
            FROM captured m
            LEFT JOIN captured p ON p.entry_id=m.parent_key AND p.selection_key=''
            LEFT JOIN captured a ON a.id=m.ancestor_id
        ), parent_options AS (
            SELECT id,immediate AS target FROM parents WHERE immediate IS NOT NULL
            UNION
            SELECT id,saved FROM parents WHERE saved IS NOT NULL
        ), parent_walk(child,node) AS (
            SELECT id,immediate FROM parents WHERE immediate IS NOT NULL AND immediate IS NOT saved
            UNION
            SELECT w.child,p.target FROM parent_walk w JOIN parent_options p ON p.id=w.node
            WHERE w.node!=w.child
        ), ancestry AS (
            SELECT p.id,CASE WHEN p.immediate IS NOT NULL AND NOT EXISTS (
                SELECT 1 FROM parent_walk w WHERE w.child=p.id AND w.node=p.id
            ) THEN p.immediate ELSE p.saved END AS ancestor_id
            FROM parents p
        )"
    )
}

fn read(db: &Connection, mut input: Read) -> Result<Value> {
    nonblank(&input.id)?;
    if input.revision_id.is_none() {
        input.id = db
            .query_row(
                "SELECT live_id FROM canonical WHERE id=?",
                [&input.id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(missing)?;
    }
    if let Some(id) = &input.revision_id {
        nonblank(id)?;
    }
    let limit = bounded(input.limit, MAX)?;
    let offset = input.offset.unwrap_or(0);
    let sql_offset = i64::try_from(offset).map_err(|_| invalid("offset is too large"))?;
    let mut item =
        revision(db, &input.id, input.revision_id.as_deref(), true)?.ok_or_else(missing)?;
    if input.revision_id.is_none() {
        for (key, sql) in [
            (
                "aliases",
                "SELECT json_group_array(spelling ORDER BY spelling) FROM live_aliases WHERE object_id=?",
            ),
            (
                "properties",
                "SELECT json_group_object(property_id,json(value_json)) FROM live_values WHERE object_id=?",
            ),
            (
                "types",
                "SELECT json_group_array(type_id ORDER BY type_id) FROM live_types WHERE object_id=?",
            ),
            (
                "fields",
                "SELECT json_group_array(json_object('property_id',p.id,'name',p.name,'value_kind',p.value_kind,'options',json(p.options)) ORDER BY p.id) FROM properties p WHERE p.id IN (SELECT property_id FROM type_properties t JOIN canonical c ON c.id=t.type_id WHERE c.live_id=?)",
            ),
        ] {
            item[key] = stored(&db.query_row(sql, [&input.id], |r| r.get::<_, String>(0))?)?;
        }
    }
    let view_sequence = input
        .revision_id
        .as_ref()
        .and_then(|_| item["sequence"].as_i64());
    let mut has_more = false;
    match item["kind"].as_str().unwrap_or_default() {
        "board" => crate::views::read(db, &mut item)?,
        "capture" => {
            item["metadata"] = stored(&db.query_row(
                "SELECT metadata FROM captures WHERE id=?",
                [&input.id],
                |r| r.get::<_, String>(0),
            )?)?;
            item["assets"] = json!(rows(
                db,
                "SELECT a.digest,a.size_bytes,c.media_type,c.role FROM capture_assets c JOIN assets a USING(digest) WHERE c.capture_id=? ORDER BY position",
                [&input.id],
                |r| Ok(
                    json!({"digest":r.get::<_,String>(0)?,"size_bytes":r.get::<_,i64>(1)?,"media_type":r.get::<_,String>(2)?,"role":r.get::<_,String>(3)?})
                )
            )?);
        }
        "note" => {
            let entries = rows(
                db,
                &format!(
                    "{VISIBILITY}
                SELECT b.value,r.content FROM revisions n JOIN json_each(n.metadata,'$.blocks') b
                JOIN public o ON o.id=json_extract(b.value,'$.id')
                JOIN revisions r ON r.id=json_extract(b.value,'$.revision_id') AND r.object_id=o.id
                WHERE n.id=?1 ORDER BY b.key LIMIT ?2 OFFSET ?3"
                ),
                params![item["revision_id"].as_str(), limit + 1, sql_offset],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
            )?;
            has_more = entries.len() > limit;
            let blocks = entries
                .into_iter()
                .take(limit)
                .map(|(entry, content)| {
                    let mut block = stored(&entry)?;
                    block["content"] = json!(content);
                    Ok(block)
                })
                .collect::<Result<Vec<_>>>()?;
            // The authoritative metadata lists the whole tree; expose only the requested visible slice.
            item["metadata"]["blocks"] = json!(
                blocks
                    .iter()
                    .map(|b| json!({
                        "id":b["id"],"revision_id":b["revision_id"],"parent_id":b["parent_id"],
                        "position":b["position"],"style":b["style"]
                    }))
                    .collect::<Vec<_>>()
            );
            item["blocks"] = json!(blocks);
        }
        "block" => {
            let mut refs = rows(db, &format!("{VISIBILITY}
                SELECT s.start_byte,s.end_byte,s.target_id,s.pinned_revision,r.id,r.content,r.title
                FROM spans s JOIN canonical c ON c.id=s.target_id
                LEFT JOIN visible o ON o.id=CASE WHEN s.pinned_revision IS NULL THEN c.live_id ELSE s.target_id END
                LEFT JOIN revisions r ON r.object_id=o.id AND r.id=COALESCE(s.pinned_revision,o.current_revision)
                WHERE s.revision_id=?1 ORDER BY s.start_byte LIMIT ?2"), params![item["revision_id"].as_str(), MAX+1], |r| {
                let resolved = r.get::<_,Option<String>>(4)?;
                Ok(json!({"start_byte":r.get::<_,i64>(0)?,"end_byte":r.get::<_,i64>(1)?,
                    "target_id":r.get::<_,String>(2)?,"pinned_revision":r.get::<_,Option<String>>(3)?,"available":resolved.is_some(),
                    "revision_id":resolved,"content":r.get::<_,Option<String>>(5)?,"title":r.get::<_,Option<String>>(6)?}))
            })?;
            item["refs_truncated"] = json!(refs.len() > MAX);
            refs.truncate(MAX);
            item["metadata"]["refs"] = json!(
                refs.iter()
                    .map(
                        |r| json!({"start_byte":r["start_byte"],"end_byte":r["end_byte"],
                "target_id":r["target_id"],"pinned_revision":r["pinned_revision"]})
                    )
                    .collect::<Vec<_>>()
            );
            item["refs"] = json!(refs);
        }
        "excerpt" => locator(db, &input.id, &mut item)?,
        "source" => {
            item["url"] = item["metadata"]["url"].clone();
            item["media_kind"] = json!(db.query_row(
                "SELECT media_kind FROM sources WHERE id=?1",
                [&input.id],
                |r| r.get::<_, String>(0)
            )?);
            let mut assets = rows(
                db,
                "SELECT digest FROM revision_assets WHERE revision_id=?1 ORDER BY digest LIMIT ?2",
                params![item["revision_id"].as_str(), MAX + 1],
                |r| r.get::<_, String>(0),
            )?;
            item["available_offline"] = json!(
                !item["content"].is_null()
                    || db
                        .prepare("SELECT 1 FROM offline_revision_assets WHERE revision_id=?")?
                        .exists([item["revision_id"].as_str()])?
            );
            item["assets_truncated"] = json!(assets.len() > MAX);
            assets.truncate(MAX);
            item["asset_digests"] = json!(assets);
        }
        "conversation" => {
            let (host, profile, session): (String, String, String) = db.query_row(
                "SELECT host,profile,session_id FROM conversations WHERE id=?1",
                [&input.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            item["host"] = json!(host);
            item["profile"] = json!(profile);
            item["session_id"] = json!(session);
            let lineage = ancestry("?1", "?2");
            let mut messages = rows(db, &format!("{VISIBILITY}{lineage}
                SELECT m.id,m.entry_id,m.selection_key,m.parent_key,a.ancestor_id,m.role,m.event_time,m.gap,m.model,m.span_json,r.id,r.content,r.author
                FROM ancestry a JOIN messages m ON m.id=a.id JOIN public o ON o.id=m.id
                JOIN revisions r ON r.object_id=o.id AND r.id=CASE WHEN ?2 IS NULL THEN o.current_revision
                    ELSE (SELECT v.id FROM revisions v WHERE v.object_id=o.id AND v.seq<=?2 ORDER BY v.version DESC LIMIT 1) END
                ORDER BY o.created_sequence,m.id LIMIT ?3 OFFSET ?4"),
                params![input.id,view_sequence,limit+1,sql_offset], message_row)?;
            has_more = messages.len() > limit;
            messages.truncate(limit);
            item["messages"] = json!(messages);
        }
        "message" => {
            let lineage = ancestry("(SELECT conversation_id FROM messages WHERE id=?1)", "?3");
            let fields = db.query_row(&format!("{VISIBILITY}{lineage}
                SELECT m.id,m.entry_id,m.selection_key,m.parent_key,a.ancestor_id,m.role,m.event_time,m.gap,m.model,m.span_json,r.id,r.content,r.author,m.conversation_id
                FROM messages m JOIN revisions r ON r.object_id=m.id AND r.id=?2 JOIN ancestry a ON a.id=m.id WHERE m.id=?1"),
                params![input.id,item["revision_id"].as_str(),view_sequence], |r| Ok((message_row(r)?,r.get::<_,String>(13)?)))?;
            item["conversation_id"] = json!(fields.1);
            for (key, value) in fields.0.as_object().into_iter().flatten() {
                item[key] = value.clone();
            }
        }
        _ => {}
    }
    if !matches!(item["kind"].as_str(), Some("note" | "conversation"))
        && (input.offset.is_some() || input.limit.is_some())
        && let Some(content) = item["content"].as_str()
    {
        let mut chars = content.chars().skip(offset);
        let part: String = chars.by_ref().take(limit).collect();
        has_more = chars.next().is_some();
        item["content"] = json!(part);
    }
    item["next_offset"] = if has_more {
        json!(offset + limit)
    } else {
        Value::Null
    };
    Ok(item)
}

fn message_row(r: &Row<'_>) -> rusqlite::Result<Value> {
    let span = r
        .get::<_, Option<String>>(9)?
        .map(|v| stored(&v))
        .transpose()
        .map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(9, rusqlite::types::Type::Text, Box::new(e))
        })?;
    Ok(
        json!({"id":r.get::<_,String>(0)?,"entry_id":r.get::<_,String>(1)?,"selection_key":r.get::<_,String>(2)?,
        "parent_key":r.get::<_,Option<String>>(3)?,"ancestor_id":r.get::<_,Option<String>>(4)?,"role":r.get::<_,String>(5)?,
        "event_time":r.get::<_,Option<String>>(6)?,"gap":r.get::<_,bool>(7)?,"model":r.get::<_,Option<String>>(8)?,
        "span":span,"revision_id":r.get::<_,String>(10)?,"content":r.get::<_,Option<String>>(11)?,"author":r.get::<_,String>(12)?}),
    )
}

pub(crate) fn locator(db: &Connection, id: &str, item: &mut Value) -> Result<()> {
    let (selector, verified, target_revision, source, current, url, available) = db.query_row(&format!("{VISIBILITY}
        SELECT a.selector_json,a.verified,a.target_revision,o.id,o.current_revision,
            COALESCE(json_extract(x.metadata,'$.url'),json_extract(s.metadata,'$.url')),
            s.content IS NOT NULL OR EXISTS(SELECT 1 FROM offline_revision_assets ra WHERE ra.revision_id=s.id)
        FROM anchors a JOIN revisions x ON x.object_id=a.id AND x.id=?2
        LEFT JOIN revisions s0 ON s0.id=a.target_revision LEFT JOIN public o ON o.id=s0.object_id
        LEFT JOIN revisions s ON s.id=s0.id AND o.id IS NOT NULL WHERE a.id=?1"),
        params![id,item["revision_id"].as_str()], |r| {
        Ok((r.get::<_,String>(0)?,r.get::<_,bool>(1)?,r.get::<_,String>(2)?,r.get::<_,Option<String>>(3)?,
            r.get::<_,Option<String>>(4)?,r.get::<_,Option<String>>(5)?,r.get::<_,bool>(6)?))
    })?;
    item["selector"] = stored(&selector)?;
    item["target_revision"] = json!(target_revision);
    item["verified"] = json!(verified);
    item["stale"] = json!(current.is_some_and(|r| r != target_revision));
    item["source_id"] = json!(source);
    item["url"] = json!(url);
    item["available_offline"] = json!(available);
    Ok(())
}

fn history(db: &Connection, input: History) -> Result<Value> {
    require_object(db, &input.id, true)?;
    let items = rows(db, "SELECT r.id,r.version,r.seq,r.title,r.author,a.kind,a.display_label,c.recorded_at,
        CASE c.operation WHEN 'edit' THEN 'update' ELSE c.operation END,
        COALESCE(i.old_version,CASE WHEN c.object_id=r.object_id THEN c.old_version END)
        FROM revisions r JOIN changes c ON c.seq=r.seq JOIN actors a ON a.id=r.author
        LEFT JOIN change_items i ON i.object_id=r.object_id AND i.seq=r.seq WHERE r.object_id=?1 ORDER BY r.version DESC LIMIT ?2",
        params![input.id, MAX+1], |r| Ok(json!({"id":input.id,"revision_id":r.get::<_,String>(0)?,"version":r.get::<_,i64>(1)?,
            "sequence":r.get::<_,i64>(2)?,"title":r.get::<_,Option<String>>(3)?,"author":r.get::<_,String>(4)?,
            "attribution":{"kind":r.get::<_,String>(5)?,"label":r.get::<_,String>(6)?},"recorded_at":r.get::<_,String>(7)?,
            "operation":r.get::<_,String>(8)?,"old_version":r.get::<_,Option<i64>>(9)?})))?;
    Ok(page(items, MAX))
}

const HIT: &str = "o.id,o.kind,r.title,r.id,o.version,o.inbox,
    COALESCE((SELECT b.parent_id FROM blocks b WHERE b.id=o.id AND b.parent_id IN (SELECT id FROM public)),
             (SELECT m.conversation_id FROM messages m WHERE m.id=o.id))";

fn hit(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(
        json!({"id":r.get::<_,String>(0)?,"kind":r.get::<_,String>(1)?,"title":r.get::<_,Option<String>>(2)?,
        "revision_id":r.get::<_,String>(3)?,"version":r.get::<_,i64>(4)?,"inbox":r.get::<_,bool>(5)?,"parent_id":r.get::<_,Option<String>>(6)?}),
    )
}

fn resolve(db: &Connection, input: Resolve) -> Result<Value> {
    let (items, scoped) = match (
        input.title,
        input.adapter,
        input.origin_namespace,
        input.external_id,
    ) {
        (Some(title), None, None, None) => {
            nonblank(&title)?;
            (rows(db, &format!("{VISIBILITY} SELECT {HIT} FROM public o JOIN revisions r ON r.id=o.current_revision
                WHERE r.title=?1 COLLATE NOCASE OR EXISTS(SELECT 1 FROM live_aliases a WHERE a.object_id=o.id AND a.spelling=?1 COLLATE NOCASE)
                ORDER BY (r.title=?1) DESC,(r.title=?1 COLLATE NOCASE) DESC,o.id LIMIT ?2"), params![title.trim(), MAX+1], hit)?, false)
        }
        (None, Some(adapter), Some(namespace), Some(external_id)) => {
            nonblank(&adapter)?;
            nonblank(&namespace)?;
            nonblank(&external_id)?;
            (rows(db, &format!("{VISIBILITY} SELECT {HIT} FROM external_refs e JOIN canonical c ON c.id=e.object_id JOIN public o ON o.id=c.live_id
                JOIN revisions r ON r.id=o.current_revision WHERE e.adapter=?1 AND e.origin_namespace=?2 AND e.external_id=?3"),
                params![adapter,namespace,external_id], hit)?, true)
        }
        _ => return Err(invalid("provide a title or a complete scoped external key")),
    };
    let status = if items.is_empty() {
        "not_found"
    } else if scoped {
        "exact"
    } else {
        "candidates"
    };
    let mut result = page(items, MAX);
    result["status"] = json!(status);
    Ok(result)
}
