use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    text: Option<String>,
    kind: Option<String>,
    inbox: Option<bool>,
    type_id: Option<String>,
    collection_id: Option<String>,
    date_from: Option<String>,
    date_to: Option<String>,
    property: Option<Property>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Property {
    property_id: String,
    value: Value,
}

// Dates refer to the object's creation change, not the latest revision.
const ELIGIBLE: &str = ", eligible AS (
    SELECT o.* FROM public o
    WHERE (?1 IS NULL OR o.kind=?1) AND (?2 IS NULL OR o.inbox=?2)
      AND (?5 IS NULL OR EXISTS(SELECT 1 FROM live_types t WHERE t.object_id=o.id AND t.type_id=?5))
      AND ((?6 IS NULL AND ?7 IS NULL) OR EXISTS(
        SELECT 1 FROM changes c WHERE c.seq=o.created_sequence
          AND (?6 IS NULL OR substr(c.recorded_at,1,10)>=?6)
          AND (?7 IS NULL OR substr(c.recorded_at,1,10)<=?7)))
      AND (?8 IS NULL OR EXISTS(
        SELECT 1 FROM live_values p WHERE p.object_id=o.id AND p.property_id=?8
          AND (p.value_json=?9 OR CASE
            WHEN json_type(p.value_json) IN ('integer','real') AND json_type(?9) IN ('integer','real')
              THEN json_extract(p.value_json,'$')=json_extract(?9,'$')
            WHEN json_type(p.value_json)='array' AND json_type(?9)='array'
              THEN NOT EXISTS(SELECT type,value FROM json_each(p.value_json) EXCEPT SELECT type,value FROM json_each(?9))
               AND NOT EXISTS(SELECT type,value FROM json_each(?9) EXCEPT SELECT type,value FROM json_each(p.value_json))
            ELSE 0 END)))
)";

const MATCHES: &str = ", exact AS (
    SELECT id,max(title_hit) AS title_hit,max(alias_hit) AS alias_hit FROM (
        SELECT o.id,1 AS title_hit,0 AS alias_hit FROM eligible o
          JOIN revisions r ON r.id=o.current_revision WHERE r.title=?10 COLLATE NOCASE
        UNION ALL
        SELECT o.id,0,1 FROM live_aliases a JOIN eligible o ON o.id=a.object_id
          WHERE a.spelling=?10 COLLATE NOCASE
    ) GROUP BY id
), matches AS MATERIALIZED (
    SELECT o.id, search_fts.rowid AS rowid, snippet(search_fts,-1,'','','…',24) AS snippet,
           bm25(search_fts,0,5,1,3) AS score
    FROM search_fts JOIN eligible o ON o.id=search_fts.object_id
    WHERE search_fts MATCH ?11
), candidates AS (SELECT id FROM matches UNION SELECT id FROM exact)";

pub(super) fn search(db: &Connection, input: Value) -> Result<Value> {
    search_impl(db, input, false)
}

pub(crate) fn shelf(db: &Connection, input: Value) -> Result<Value> {
    search_impl(db, input, true)
}

fn search_impl(db: &Connection, mut input: Value, shelf: bool) -> Result<Value> {
    if shelf {
        input["reader_shelf"] = json!(true);
    }
    let (offset, prefix) = super::cursor(db, &mut input)?;
    if shelf {
        input.as_object_mut().unwrap().remove("reader_shelf");
    }
    let input: Search =
        serde_json::from_value(input).map_err(|_| invalid("invalid query fields"))?;
    let limit = bounded(input.limit, 20)?;
    let count = limit + 1;
    for id in [
        input.kind.as_deref(),
        input.type_id.as_deref(),
        input.collection_id.as_deref(),
        input.property.as_ref().map(|p| p.property_id.as_str()),
    ]
    .into_iter()
    .flatten()
    {
        nonblank(id)?;
    }
    for date in [input.date_from.as_deref(), input.date_to.as_deref()]
        .into_iter()
        .flatten()
    {
        let valid: bool = db.query_row(
            "SELECT COALESCE(length(?1)=10 AND date(?1,'+0 days')=?1,0)",
            [date],
            |r| r.get(0),
        )?;
        if !valid {
            return Err(invalid("search dates must use YYYY-MM-DD"));
        }
    }
    if matches!((&input.date_from, &input.date_to), (Some(from), Some(to)) if from > to) {
        return Err(invalid("search date range is reversed"));
    }
    let text = input
        .text
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if !shelf
        && text.is_none()
        && input.kind.is_none()
        && input.inbox.is_none()
        && input.type_id.is_none()
        && input.property.is_none()
        && input.date_from.is_none()
        && input.date_to.is_none()
    {
        return Err(invalid("search requires text or a filter"));
    }
    if text.is_some_and(|s| s.contains('\0')) {
        return Err(invalid("search text contains NUL"));
    }
    let literal = text.map(|s| format!("\"{}\"", s.replace('"', "\"\"")));
    let property_id = input.property.as_ref().map(|p| p.property_id.as_str());
    let property_value = input.property.as_ref().map(|p| p.value.to_string());
    let args = params![
        input.kind,
        input.inbox,
        count,
        offset,
        input.type_id,
        input.date_from,
        input.date_to,
        property_id,
        property_value,
        text,
        literal,
        input.collection_id
    ];
    const SHELF: &str = ", eligible AS (
        SELECT o.* FROM public o WHERE ?1 IS NULL OR o.kind=?1
        OR (?1='note' AND o.kind='block')
        OR (?1='conversation' AND o.kind='message')
        OR (?1='source' AND o.kind='excerpt'))";
    let shelf_title = "COALESCE(r.title,json_extract(cap.metadata,'$.reading_context.title'),
        json_extract(r.metadata,'$.url'))";
    if !shelf && input.collection_id.is_some() {
        return Err(invalid("collection scope requires shelf"));
    }
    const SCOPE: &str = "AND (?12 IS NULL OR o.id IN (
        SELECT c.live_id FROM public v JOIN revisions vr ON vr.id=v.current_revision
        JOIN json_each(vr.metadata,'$.members') member JOIN canonical c ON c.id=member.value
        WHERE v.kind='collection' AND v.id=?12))";
    let mut items = if shelf && text.is_some() {
        rows(
            db,
            &format!("{VISIBILITY}{SHELF}{MATCHES},
                owners(hit,id) AS (
                    SELECT k.id,COALESCE(m.conversation_id,k.id)
                    FROM candidates k LEFT JOIN messages m ON m.id=k.id
                    UNION
                    SELECT w.hit,b.parent_id FROM owners w JOIN blocks b ON b.id=w.id
                ), ranked AS (
                    SELECT w.hit,w.id,m.snippet,x.id IS NULL AS inexact,m.score,
                           row_number() OVER(PARTITION BY w.id ORDER BY x.id IS NULL,m.score,w.hit) AS rank
                    FROM owners w JOIN public o ON o.id=w.id
                    LEFT JOIN matches m ON m.id=w.hit LEFT JOIN exact x ON x.id=w.hit
                    WHERE o.kind NOT IN ('block','message')
                )
                SELECT o.id,o.kind,{shelf_title},r.id,
                       COALESCE(k.snippet,substr(r.content,1,240),r.title,''),
                       CASE WHEN k.hit=o.id THEN 0
                        WHEN o.kind='note' THEN (
                            SELECT count(*) FROM json_each(r.metadata,'$.blocks') b
                            JOIN public v ON v.id=json_extract(b.value,'$.id')
                            WHERE b.key < (SELECT j.key FROM json_each(r.metadata,'$.blocks') j
                                WHERE json_extract(j.value,'$.id')=k.hit))
                        WHEN o.kind='conversation' THEN (
                            SELECT count(*) FROM messages m JOIN public v ON v.id=m.id
                            JOIN public h ON h.id=k.hit WHERE m.conversation_id=o.id
                            AND (v.created_sequence,v.id)<(h.created_sequence,h.id))
                        ELSE 0 END
                FROM ranked k JOIN public o ON o.id=k.id JOIN revisions r ON r.id=o.current_revision
                LEFT JOIN captures cap ON cap.id=o.id
                WHERE k.rank=1 AND (?1 IS NULL OR o.kind=?1 OR (?1='source' AND o.kind='excerpt'))
                {SCOPE}
                ORDER BY k.inexact,k.score,k.hit LIMIT ?3 OFFSET ?4"),
            args,
            shelf_hit,
        )?
    } else if shelf {
        rows(
            db,
            &format!("{VISIBILITY}{SHELF}
                SELECT o.id,o.kind,{shelf_title},r.id,
                       COALESCE(substr(r.content,1,240),substr(json_extract(cap.metadata,'$.comment'),1,240),''),0
                FROM eligible o JOIN revisions r ON r.id=o.current_revision
                LEFT JOIN captures cap ON cap.id=o.id
                WHERE o.kind NOT IN ('block','message')
                {SCOPE}
                ORDER BY CASE WHEN o.kind='collection' THEN coalesce(json_extract(r.metadata,'$.pinned'),0) ELSE 0 END DESC,
                    o.created_sequence DESC,o.id LIMIT ?3 OFFSET ?4"),
            args,
            shelf_hit,
        )?
    } else if text.is_some() {
        rows(db, &format!("{VISIBILITY}{ELIGIBLE}{MATCHES}
            SELECT {HIT},COALESCE(m.snippet,substr(r.content,1,240),r.title),
                x.title_hit IS 1 OR EXISTS(SELECT 1 FROM search_fts WHERE rowid=m.rowid AND title MATCH ?11),
                EXISTS(SELECT 1 FROM search_fts WHERE rowid=m.rowid AND body MATCH ?11),
                x.alias_hit IS 1 OR EXISTS(SELECT 1 FROM search_fts WHERE rowid=m.rowid AND aliases MATCH ?11)
            FROM candidates k JOIN eligible o ON o.id=k.id JOIN revisions r ON r.id=o.current_revision
            LEFT JOIN matches m ON m.id=o.id LEFT JOIN exact x ON x.id=o.id
            ORDER BY x.id IS NULL,m.score,o.id LIMIT ?3 OFFSET ?4"), &args[..11], search_hit)?
    } else {
        rows(
            db,
            &format!(
                "{VISIBILITY}{ELIGIBLE} SELECT {HIT},substr(r.content,1,240),0,0,0
            FROM eligible o JOIN revisions r ON r.id=o.current_revision
            ORDER BY o.created_sequence DESC,o.id LIMIT ?3 OFFSET ?4"
            ),
            &args[..9],
            search_hit,
        )?
    };
    let truncated = items.len() > limit;
    items.truncate(limit);
    for item in &mut items {
        if !shelf && item["kind"] == "excerpt" {
            let id = item["id"].as_str().unwrap_or_default().to_owned();
            locator(db, &id, item)?;
        } else if item["kind"] == "message" {
            item["conversation_id"] = item["parent_id"].clone();
        }
    }
    let next_cursor = truncated.then(|| format!("{prefix}{}", offset + limit));
    Ok(json!({"items":items,"truncated":truncated,"next_cursor":next_cursor}))
}

fn shelf_hit(row: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id":row.get::<_,String>(0)?, "kind":row.get::<_,String>(1)?,
        "title":row.get::<_,Option<String>>(2)?, "revision_id":row.get::<_,String>(3)?,
        "snippet":row.get::<_,String>(4)?, "offset":row.get::<_,u32>(5)?
    }))
}

fn search_hit(row: &Row<'_>) -> rusqlite::Result<Value> {
    let mut item = hit(row)?;
    let snippet = json!(row.get::<_, Option<String>>(7)?);
    item["text"] = snippet.clone();
    item["snippet"] = snippet;
    let mut fields = Vec::new();
    for (index, field) in [(8, "title"), (9, "body"), (10, "aliases")] {
        if row.get::<_, bool>(index)? {
            fields.push(field);
        }
    }
    item["matched_fields"] = json!(fields);
    Ok(item)
}
