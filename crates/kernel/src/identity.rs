use crate::{
    Error, Result,
    knowledge::{Write, field, index_search, invalid, uid},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn conflict() -> Error {
    Error::Conflict("identity or metadata changed; review again".into())
}
fn valid_options(kind: &str, options: &[String]) -> bool {
    match kind {
        "select" | "multi_select" => {
            !options.is_empty()
                && options.iter().all(|s| !s.trim().is_empty())
                && options.iter().collect::<BTreeSet<_>>().len() == options.len()
        }
        "text" | "date" | "url" | "number" | "boolean" => options.is_empty(),
        _ => false,
    }
}
fn valid_value(kind: &str, options: &[String], v: &Value) -> bool {
    let choice = |v: &Value| v.as_str().is_some_and(|s| options.iter().any(|o| o == s));
    match kind {
        "text" => v.is_string(),
        "number" => v.as_f64().is_some_and(f64::is_finite),
        "boolean" => v.is_boolean(),
        "date" => v.as_str().is_some_and(|s| {
            s.len() == 10
                && time::Date::parse(s, &time::format_description::well_known::Iso8601::DEFAULT)
                    .is_ok()
        }),
        "url" => v.as_str().is_some_and(|s| {
            url::Url::parse(s).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
        }),
        "select" => choice(v),
        "multi_select" => v.as_array().is_some_and(|a| {
            a.iter().all(choice)
                && a.iter()
                    .filter_map(Value::as_str)
                    .collect::<BTreeSet<_>>()
                    .len()
                    == a.len()
        }),
        _ => false,
    }
}
fn concept(db: &Connection, id: &str) -> Result<()> {
    if !db.prepare("SELECT 1 FROM objects o JOIN canonical c ON c.id=o.id WHERE o.id=?1 AND o.kind='concept' AND o.trash_sequence IS NULL AND c.live_id=o.id AND NOT EXISTS(SELECT 1 FROM relations WHERE id=o.id) AND NOT EXISTS(SELECT 1 FROM predicates WHERE id=o.id)")?.exists([id])? {return Err(invalid("expected a live concept"))}
    Ok(())
}
pub(crate) fn preview(db: &Connection, id: &str, to: &str) -> Result<Value> {
    concept(db, id)?;
    concept(db, to)?;
    if id == to
        || db
            .prepare("SELECT 1 FROM merges WHERE survivor=? AND undone IS NULL")?
            .exists([id])?
    {
        return Err(conflict());
    }
    let seq: i64 = db.query_row("SELECT seq FROM library", [], |r| r.get(0))?;
    let mut result = json!({"id":id,"survivor_id":to,"sequence":seq,"items":[]});
    for (name, sql) in [
        (
            "self_links",
            "SELECT l.id FROM relations l JOIN canonical s ON s.id=l.subject JOIN canonical t ON t.id=l.target
             WHERE l.retired_sequence IS NULL AND s.live_id IN (?1,?2) AND t.live_id IN (?1,?2)",
        ),
        (
            "cycles",
            "WITH RECURSIVE links AS (
                SELECT s.live_id a,t.live_id b,predicate FROM relations l
                JOIN canonical s ON s.id=l.subject JOIN canonical t ON t.id=l.target
                WHERE retired_sequence IS NULL AND predicate IN ('part_of','supersedes')
             ), paths(start,node,predicate) AS (
                SELECT a,b,predicate FROM links WHERE a IN (?1,?2)
                UNION SELECT start,l.b,l.predicate FROM paths p JOIN links l ON p.node=l.a AND p.predicate=l.predicate
             ) SELECT DISTINCT predicate FROM paths WHERE node IN (?1,?2) AND node<>start",
        ),
        (
            "duplicate_edges",
            "WITH projected AS (SELECT l.id,l.predicate,l.qualifiers,l.valid_from,l.valid_to,CASE WHEN s.live_id=?1 THEN ?2 ELSE s.live_id END a,CASE WHEN t.live_id=?1 THEN ?2 ELSE t.live_id END b,p.symmetric FROM relations l JOIN predicates p ON p.key=l.predicate JOIN canonical s ON s.id=l.subject JOIN canonical t ON t.id=l.target WHERE l.retired_sequence IS NULL AND (s.live_id IN (?1,?2) OR t.live_id IN (?1,?2))) SELECT id FROM (SELECT id,count(*) OVER(PARTITION BY predicate,qualifiers,valid_from,valid_to,iif(symmetric,min(a,b),a),iif(symmetric,max(a,b),b)) n FROM projected) WHERE n>1",
        ),
        (
            "conflicting_fields",
            "SELECT a.property_id FROM live_values a JOIN live_values b USING(property_id)
             WHERE a.object_id=?1 AND b.object_id=?2 AND a.value_json<>b.value_json",
        ),
    ] {
        let ids = db
            .prepare(&format!("{sql} ORDER BY 1"))?
            .query_map([id, to], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        result[name] = json!(ids);
    }
    Ok(result)
}
fn refresh(db: &Connection, id: &str) -> Result<()> {
    db.execute("DELETE FROM search_fts WHERE object_id=?", [id])?;
    index_search(db, Some(id))
}
pub(crate) fn update(w: &Write<'_>, input: Value) -> Result<Value> {
    let db = w.db;
    let id = field(&input, "id")?;
    let action = field(&input, "action")?;
    let (version,revision,trashed,live,kind):(i64,String,bool,String,String)=db.query_row("SELECT version,current_revision,trash_sequence IS NOT NULL,live_id,kind FROM objects o JOIN canonical c USING(id) WHERE o.id=? AND (kind<>'concept' OR (NOT EXISTS(SELECT 1 FROM relations WHERE id=o.id) AND NOT EXISTS(SELECT 1 FROM predicates WHERE id=o.id)))",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional()?.ok_or_else(||Error::NotFound("unknown object".into()))?;
    if trashed != (action == "restore")
        || (live != id) != (action == "undo_merge")
        || input
            .get("expected_version")
            .is_some_and(|v| v.as_i64() != Some(version))
    {
        return Err(conflict());
    }
    let mut result = json!({"id":id,"version":version,"revision_id":revision,"sequence":w.seq});
    let enabled = || {
        input["enabled"]
            .as_bool()
            .ok_or_else(|| invalid("expected enabled boolean"))
    };
    match action {
        "alias" => {
            let spelling = field(&input, "spelling")?.trim();
            db.execute(
                "INSERT INTO aliases VALUES (?,?) ON CONFLICT DO NOTHING",
                [id, spelling],
            )?;
            refresh(db, id)?;
        }
        "define_property" => {
            concept(db, id)?;
            let property = uid();
            let name = field(&input, "name")?;
            let k = field(&input, "value_kind")?;
            let options: Vec<String> =
                serde_json::from_value(input.get("options").cloned().unwrap_or(json!([])))?;
            if !valid_options(k, &options) {
                return Err(invalid("invalid property definition"));
            }
            db.execute(
                "INSERT INTO properties VALUES (?,?,?,?)",
                params![property, name, k, json!(options).to_string()],
            )?;
            db.execute(
                "INSERT INTO type_properties VALUES (?,?)",
                params![id, property],
            )?;
            result["property_id"] = json!(property);
        }
        "set_membership" => {
            concept(db, id)?;
            let p = field(&input, "property_id")?;
            if !db
                .prepare("SELECT 1 FROM properties WHERE id=?")?
                .exists([p])?
            {
                return Err(invalid("unknown property"));
            }
            db.execute(
                if enabled()? {
                    "INSERT INTO type_properties VALUES (?,?) ON CONFLICT DO NOTHING"
                } else {
                    "DELETE FROM type_properties WHERE type_id IN (SELECT id FROM canonical WHERE live_id=?) AND property_id=?"
                },
                [id, p],
            )?;
        }
        "set_type" => {
            let t = field(&input, "type_id")?;
            concept(db, t)?;
            db.execute(
                if enabled()? {
                    "INSERT INTO object_types VALUES (?,?) ON CONFLICT DO NOTHING"
                } else {
                    "DELETE FROM object_types WHERE object_id IN (SELECT id FROM canonical WHERE live_id=?)
                     AND type_id IN (SELECT id FROM canonical WHERE live_id=?)"
                },
                [id, t],
            )?;
            db.execute("INSERT OR IGNORE INTO change_items SELECT ?1,id,version,version FROM objects WHERE id=?2",params![w.seq,t])?;
        }
        "set_property" => {
            let p = field(&input, "property_id")?;
            let (k,options):(String,String)=db.query_row(
                "SELECT p.value_kind,p.options FROM properties p JOIN type_properties t ON t.property_id=p.id
                 JOIN canonical c ON c.id=t.type_id JOIN live_types o ON o.type_id=c.live_id
                 WHERE o.object_id=? AND p.id=?",[id,p],|r|Ok((r.get(0)?,r.get(1)?)))
                .optional()?.ok_or_else(||invalid("property not assigned to object type"))?;
            let previous: Option<String> = db
                .query_row(
                    "SELECT value_json FROM live_values WHERE object_id=? AND property_id=?",
                    [id, p],
                    |r| r.get(0),
                )
                .optional()?;
            if previous
                .as_deref()
                .map(serde_json::from_str::<Value>)
                .transpose()?
                .as_ref()
                != input.get("expected_value")
            {
                return Err(conflict());
            }
            let mut value = input["value"].clone();
            if !valid_value(&k, &serde_json::from_str::<Vec<String>>(&options)?, &value) {
                return Err(invalid("invalid typed value"));
            }
            if let Some(a) = value.as_array_mut() {
                a.sort_unstable_by(|a, b| a.as_str().cmp(&b.as_str()));
            }
            db.execute("INSERT INTO property_values VALUES (?,?,?) ON CONFLICT(object_id,property_id) DO UPDATE SET value_json=excluded.value_json",params![id,p,value.to_string()])?;
            db.execute("INSERT OR IGNORE INTO change_items
                SELECT ?1,o.id,o.version,o.version FROM objects o JOIN live_types t ON t.type_id=o.id
                JOIN canonical c ON c.live_id=o.id JOIN type_properties p ON p.type_id=c.id
                WHERE t.object_id=?2 AND p.property_id=?3",params![w.seq,id,p])?;
        }
        "merge" | "undo_merge" => {
            if !w.human {
                return Err(invalid("human review required"));
            }
            let to = if action == "merge" {
                let to = field(&input, "survivor_id")?;
                let report = preview(db, id, to)?;
                if input["preview_sequence"].as_i64() != Some(w.seq - 1)
                    || report["self_links"] != json!([])
                    || report["cycles"] != json!([])
                    || report["conflicting_fields"] != json!([])
                {
                    return Err(conflict());
                }
                db.execute(
                    "INSERT INTO merges(seq,loser,survivor) VALUES (?,?,?)",
                    params![w.seq, id, to],
                )?;
                to
            } else {
                let seq = input["merge_sequence"].as_i64().ok_or_else(conflict)?;
                if db.prepare("SELECT 1 FROM change_items WHERE object_id IN (?1,?2) AND seq>?3 UNION ALL SELECT 1 FROM relations WHERE (subject IN (?1,?2) OR target IN (?1,?2)) AND (recorded_sequence>?3 OR retired_sequence>?3 OR id IN (SELECT object_id FROM change_items WHERE seq>?3))")?.exists(params![id,live,seq])? || db.execute("UPDATE merges SET undone=? WHERE seq=? AND loser=? AND undone IS NULL",params![w.seq,seq,id])?!=1{return Err(conflict())}
                &live
            };
            db.execute(
                "INSERT INTO change_items SELECT ?1,id,version,version FROM objects WHERE id=?2",
                params![w.seq, to],
            )?;
            refresh(db, id)?;
            refresh(db, to)?;
            result["survivor_id"] = json!(to);
        }
        "trash" | "restore" => {
            if !w.human
                || input["expected_version"].as_i64() != Some(version)
                || kind == "block"
                || kind == "message"
                || db
                    .prepare("SELECT 1 FROM merges WHERE survivor=? AND undone IS NULL")?
                    .exists([id])?
            {
                return Err(conflict());
            }
            db.execute(
                "UPDATE objects SET trash_sequence=? WHERE id=?",
                params![(action == "trash").then_some(w.seq), id],
            )?;
            if matches!(kind.as_str(), "note" | "conversation") {
                crate::interchange::reindex(db)?;
            } else {
                refresh(db, id)?;
            }
        }
        _ => return Err(invalid("unknown identity action")),
    }
    Ok(result)
}
pub(crate) fn validate(db: &Connection) -> Result<()> {
    if db.prepare("SELECT 1 FROM merges m JOIN objects a ON a.id=m.loser JOIN objects b ON b.id=m.survivor
        JOIN changes c ON c.seq=m.seq JOIN actors r ON r.id=c.actor
        LEFT JOIN changes u ON u.seq=m.undone LEFT JOIN actors reviewer ON reviewer.id=u.actor
        WHERE a.kind<>'concept' OR b.kind<>'concept' OR r.kind<>'human' OR c.object_id<>m.loser OR c.operation<>'update'
        OR NOT EXISTS(SELECT 1 FROM change_items i WHERE i.seq=m.seq AND i.object_id=m.survivor)
        OR (m.undone IS NOT NULL AND (u.object_id<>m.loser OR reviewer.kind<>'human' OR u.operation<>'update'))
        OR (m.undone IS NULL AND (a.trash_sequence IS NOT NULL OR b.trash_sequence IS NOT NULL
            OR EXISTS(SELECT 1 FROM merges n WHERE n.loser=m.survivor AND n.undone IS NULL)))
        UNION ALL SELECT 1 FROM relations l JOIN canonical s ON s.id=l.subject JOIN canonical t ON t.id=l.target
        WHERE l.retired_sequence IS NULL AND s.live_id=t.live_id")?.exists([])? {
        return Err(Error::Corrupt("invalid redirects".into()))
    }
    let mut stmt=db.prepare("SELECT value_kind,options,value_json FROM properties p LEFT JOIN property_values v ON v.property_id=p.id")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let k: String = row.get(0)?;
        let opts: Vec<String> = serde_json::from_str(&row.get::<_, String>(1)?)?;
        let value: Option<String> = row.get(2)?;
        if !valid_options(&k, &opts)
            || if let Some(v) = value {
                !valid_value(&k, &opts, &serde_json::from_str(&v)?)
            } else {
                false
            }
        {
            return Err(Error::Corrupt("invalid property".into()));
        }
    }
    Ok(())
}
