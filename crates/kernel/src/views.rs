use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    Error, Result,
    capture::is_uuid_v7,
    knowledge::{Write, field, invalid, uid},
    relation,
};

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Board {
    placements: Vec<Placement>,
    lines: Vec<Line>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Placement {
    id: String,
    object_id: String,
    x: f64,
    y: f64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Line {
    id: String,
    from: String,
    to: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Create {
    Board { title: String },
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    Place {
        object_id: String,
        x: f64,
        y: f64,
    },
    Move {
        placement_id: String,
        x: f64,
        y: f64,
    },
    Remove {
        placement_id: String,
    },
    Line {
        from: String,
        to: String,
    },
    Undo,
    Promote {
        line_id: String,
        predicate: String,
        confirmed: bool,
        #[serde(default)]
        evidence: Vec<Value>,
    },
}

impl Board {
    fn placement(&self, id: &str) -> Result<&Placement> {
        self.placements
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| missing("placement"))
    }

    fn valid(&self) -> bool {
        let mut ids = HashSet::new();
        if !self.placements.iter().all(|p| {
            is_uuid_v7(&p.id)
                && is_uuid_v7(&p.object_id)
                && p.x.is_finite()
                && p.y.is_finite()
                && ids.insert(p.id.as_str())
        }) {
            return false;
        }
        self.lines
            .iter()
            .all(|l| l.from != l.to && ids.contains(l.from.as_str()) && ids.contains(l.to.as_str()))
            && self
                .lines
                .iter()
                .all(|l| is_uuid_v7(&l.id) && ids.insert(l.id.as_str()))
    }
}

fn missing(what: &str) -> Error {
    Error::NotFound(format!("{what} not found"))
}

fn corrupt() -> Error {
    Error::Corrupt("invalid stored board snapshot".into())
}

// Resolve stable identities without exposing internal or trashed objects.
fn resolve(db: &Connection, id: &str) -> Result<Option<(String, String, Option<String>)>> {
    Ok(db.prepare_cached(
        "SELECT o.id,r.id,COALESCE(r.title,json_extract(cap.metadata,'$.reading_context.title'))
         FROM canonical c JOIN objects o ON o.id=c.live_id
         JOIN revisions r ON r.id=o.current_revision
         LEFT JOIN captures cap ON cap.id=o.id AND o.kind='capture'
         WHERE c.id=?1 AND NOT EXISTS(SELECT 1 FROM hidden_objects WHERE id IN (c.id,o.id))
           AND NOT EXISTS(SELECT 1 FROM relations WHERE id=o.id)
           AND (o.kind<>'concept' OR NOT EXISTS(SELECT 1 FROM predicates WHERE id=o.id))"
    )?.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?)
}

fn live_id(db: &Connection, id: &str) -> Result<String> {
    resolve(db, id)?
        .map(|(id, _, _)| id)
        .ok_or_else(|| missing("live public object"))
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Collection {
    members: Vec<String>,
    pinned: bool,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum CollectionEdit {
    Rename { title: String },
    Pin { enabled: bool },
    Membership { object_id: String, enabled: bool },
}

fn collection_title(title: &str) -> Result<&str> {
    let title = title.trim();
    if title.is_empty() || title.len() > 1024 {
        return Err(invalid("collection title must be 1–1024 bytes"));
    }
    Ok(title)
}

pub(crate) fn create_collection(w: &Write<'_>, input: Value) -> Result<Value> {
    let title = collection_title(field(&input, "title")?)?;
    let id = w.create(
        "collection",
        Some(title),
        None,
        &serde_json::to_value(Collection::default())?,
        false,
    )?;
    Ok(json!({"id":id,"version":1,"revision_id":w.revision(&id)?}))
}

pub(crate) fn update_collection(w: &Write<'_>, mut input: Value) -> Result<Value> {
    let id = field(&input, "id")?.to_owned();
    let expected = input["expected_version"]
        .as_i64()
        .ok_or_else(|| invalid("missing expected version"))?;
    w.require(&id, expected)?;
    let (mut title, metadata): (String, String) =
        w.db.query_row(
            "SELECT r.title,r.metadata FROM objects o JOIN revisions r ON r.id=o.current_revision
         WHERE o.id=?1 AND o.kind='collection'",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| missing("collection"))?;
    let mut collection: Collection = serde_json::from_str(&metadata)?;
    let fields = input
        .as_object_mut()
        .ok_or_else(|| invalid("expected collection edit"))?;
    for key in ["action", "id", "expected_version"] {
        fields.remove(key);
    }
    match serde_json::from_value(input)? {
        CollectionEdit::Rename { title: name } => title = collection_title(&name)?.to_owned(),
        CollectionEdit::Pin { enabled } => collection.pinned = enabled,
        CollectionEdit::Membership { object_id, enabled } => {
            let member = live_id(w.db, &object_id)?;
            if enabled && !w.db.prepare("SELECT 1 FROM objects WHERE id=? AND kind NOT IN ('collection','block','message')")?.exists([&member])? {
                return Err(invalid("collections contain top-level items only"));
            }
            let mut aliases = w.db.prepare("SELECT id FROM canonical WHERE live_id=?")?;
            let aliases = aliases
                .query_map([&member], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<HashSet<_>>>()?;
            collection.members.retain(|id| !aliases.contains(id));
            if enabled {
                collection.members.push(member);
            }
        }
    }
    let version = w.revise(
        &id,
        expected,
        Some(&title),
        None,
        &serde_json::to_value(collection)?,
    )?;
    Ok(json!({"id":id,"version":version,"revision_id":w.revision(&id)?}))
}

pub(crate) fn create(w: &Write<'_>, input: Value) -> Result<Value> {
    let Create::Board { title } = serde_json::from_value(input)?;
    if title.trim().is_empty() {
        return Err(invalid("board title must not be blank"));
    }
    let id = w.create(
        "board",
        Some(&title),
        None,
        &serde_json::to_value(Board::default())?,
        false,
    )?;
    Ok(json!({"id":id,"version":1,"revision_id":w.revision(&id)?}))
}

pub(crate) fn update(w: &Write<'_>, mut input: Value) -> Result<Value> {
    let id = field(&input, "id")?.to_owned();
    let expected = input["expected_version"]
        .as_i64()
        .ok_or_else(|| invalid("expected_version must be an integer"))?;
    let fields = input
        .as_object_mut()
        .ok_or_else(|| invalid("expected board edit"))?;
    fields.remove("action");
    fields.remove("id");
    fields.remove("expected_version");
    let edit: Edit = serde_json::from_value(input)?;
    w.require(&id, expected)?;
    let (title, metadata): (String, String) =
        w.db.query_row(
            "SELECT r.title,r.metadata FROM objects o JOIN revisions r ON r.id=o.current_revision
         WHERE o.id=?1 AND o.kind='board'",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| missing("board"))?;
    let mut board: Board = serde_json::from_str(&metadata).map_err(|_| corrupt())?;
    let mut result = json!({"id":id});
    match edit {
        Edit::Place { object_id, x, y } => {
            let placement = Placement {
                id: uid(),
                object_id: live_id(w.db, &object_id)?,
                x,
                y,
            };
            result["placement_id"] = json!(placement.id);
            board.placements.push(placement);
        }
        Edit::Move { placement_id, x, y } => {
            let placement = board
                .placements
                .iter_mut()
                .find(|p| p.id == placement_id)
                .ok_or_else(|| missing("placement"))?;
            placement.x = x;
            placement.y = y;
        }
        Edit::Remove { placement_id } => {
            board.placement(&placement_id)?;
            board.placements.retain(|p| p.id != placement_id);
            board
                .lines
                .retain(|l| l.from != placement_id && l.to != placement_id);
        }
        Edit::Line { from, to } => {
            board.placement(&from)?;
            board.placement(&to)?;
            let line = Line {
                id: uid(),
                from,
                to,
            };
            result["line_id"] = json!(line.id);
            board.lines.push(line);
        }
        Edit::Undo => {
            let previous: String =
                w.db.query_row(
                    "SELECT metadata FROM revisions WHERE object_id=?1 AND version=?2 - 1",
                    (&id, expected),
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(|| invalid("board has no prior snapshot"))?;
            board = serde_json::from_str(&previous).map_err(|_| corrupt())?;
        }
        Edit::Promote {
            line_id,
            predicate,
            confirmed,
            evidence,
        } => {
            if !w.human || !confirmed {
                return Err(invalid(
                    "promoting a visual line requires human confirmation",
                ));
            }
            let line = board
                .lines
                .iter()
                .find(|line| line.id == line_id)
                .ok_or_else(|| missing("visual line"))?;
            let subject = live_id(w.db, &board.placement(&line.from)?.object_id)?;
            let target = live_id(w.db, &board.placement(&line.to)?.object_id)?;
            return relation::relate(
                w,
                json!({"subject":subject,"target":target,"predicate":predicate,"evidence":evidence}),
            );
        }
    }
    if !board.valid() {
        return Err(invalid(
            "invalid board geometry or placement/line identities",
        ));
    }
    let version = w.revise(
        &id,
        expected,
        Some(&title),
        None,
        &serde_json::to_value(board)?,
    )?;
    result["version"] = json!(version);
    result["revision_id"] = json!(w.revision(&id)?);
    Ok(result)
}

pub(crate) fn read(db: &Connection, item: &mut Value) -> Result<()> {
    let mut placements = item["metadata"]["placements"].clone();
    for placement in placements.as_array_mut().ok_or_else(corrupt)? {
        let object_id = placement["object_id"].as_str().ok_or_else(corrupt)?;
        if let Some((id, revision, title)) = resolve(db, object_id)? {
            placement["available"] = json!(true);
            placement["resolved_id"] = json!(id);
            placement["revision_id"] = json!(revision);
            placement["title"] = json!(title);
        } else {
            placement["available"] = json!(false);
            placement["resolved_id"] = Value::Null;
            placement["revision_id"] = Value::Null;
            placement["title"] = Value::Null;
        }
    }
    item["placements"] = placements;
    item["lines"] = item["metadata"]["lines"].clone();
    Ok(())
}

pub(crate) fn validate(db: &Connection) -> Result<()> {
    let mut snapshots = db.prepare(
        "SELECT r.title,r.metadata,r.seq FROM revisions r JOIN objects o ON o.id=r.object_id WHERE o.kind='board'"
    )?;
    // A valid historical reference can later be trashed or redirected, but it
    // must still identify a public object in the imported library.
    let mut public = db.prepare(
        "SELECT 1 FROM objects o WHERE o.id=?1 AND o.created_sequence<=?2
           AND NOT EXISTS(SELECT 1 FROM relations WHERE id=o.id)
           AND (o.kind<>'concept' OR NOT EXISTS(SELECT 1 FROM predicates WHERE id=o.id))",
    )?;
    let mut rows = snapshots.query([])?;
    while let Some(row) = rows.next()? {
        let title: Option<String> = row.get(0)?;
        let metadata: String = row.get(1)?;
        let sequence: i64 = row.get(2)?;
        let board: Board = serde_json::from_str(&metadata).map_err(|_| corrupt())?;
        if title.is_none_or(|title| title.trim().is_empty()) || !board.valid() {
            return Err(corrupt());
        }
        for placement in board.placements {
            if !public.exists((&placement.object_id, sequence))? {
                return Err(corrupt());
            }
        }
    }
    Ok(())
}
