use std::collections::{HashMap, HashSet};

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    Error, Result,
    knowledge::{Write, invalid},
};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Create {
    Note {
        title: Option<String>,
        text: String,
        #[serde(default)]
        refs: Vec<Reference>,
    },
    Block {
        parent_id: String,
        position: i64,
        expected_version: i64,
        #[serde(default)]
        style: Style,
        text: String,
        #[serde(default)]
        refs: Vec<Reference>,
    },
    Concept {
        title: String,
    },
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Update {
    Edit {
        id: String,
        expected_version: i64,
        text: Option<String>,
        title: Option<String>,
        refs: Option<Vec<Reference>>,
        note_version: Option<i64>,
    },
    Move {
        id: String,
        expected_version: i64,
        parent_id: String,
        position: i64,
        from_version: i64,
        to_version: i64,
    },
    Split {
        id: String,
        expected_version: i64,
        note_version: i64,
        at_byte: usize,
    },
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Style {
    #[default]
    Paragraph,
    Heading,
    List,
}

impl Style {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Paragraph => "paragraph",
            Self::Heading => "heading",
            Self::List => "list",
        }
    }
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Reference {
    start_byte: usize,
    end_byte: usize,
    target_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pinned_revision: Option<String>,
}

impl Reference {
    pub(crate) fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            start_byte: row.get(0)?,
            end_byte: row.get(1)?,
            target_id: row.get(2)?,
            pinned_revision: row.get(3)?,
        })
    }

    pub(crate) fn advance(&self, text: &str, end: &mut usize) -> bool {
        if self.start_byte < *end
            || self.start_byte >= self.end_byte
            || text.get(self.start_byte..self.end_byte).is_none()
        {
            return false;
        }
        *end = self.end_byte;
        true
    }
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct SnapshotBlock {
    pub(crate) id: String,
    pub(crate) revision_id: String,
    pub(crate) parent_id: String,
    pub(crate) position: i64,
    pub(crate) style: String,
}

impl SnapshotBlock {
    pub(crate) fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            revision_id: row.get(1)?,
            parent_id: row.get(2)?,
            position: row.get(3)?,
            style: row.get(4)?,
        })
    }
}

fn result(w: &Write<'_>, id: &str) -> Result<Value> {
    Ok(json!({"id":id,"version":w.version(id)?,"revision_id":w.revision(id)?}))
}

fn title_value(title: &str) -> Result<&str> {
    if title.trim().is_empty() {
        return Err(invalid("title must not be blank"));
    }
    Ok(title)
}

fn validate_refs(w: &Write<'_>, text: &str, refs: &mut [Reference]) -> Result<()> {
    refs.sort_unstable_by_key(|r| r.start_byte);
    let mut last_end = 0;
    for r in refs {
        if !r.advance(text, &mut last_end) {
            return Err(invalid(
                "reference spans must be nonempty, non-overlapping UTF-8 byte ranges",
            ));
        }
        let exists: bool = w.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM objects o WHERE o.id=?1 AND o.trash_sequence IS NULL
               AND (o.kind!='concept' OR (
                   NOT EXISTS(SELECT 1 FROM predicates p WHERE p.id=o.id)
                   AND NOT EXISTS(SELECT 1 FROM relations l WHERE l.id=o.id)))
               AND (?2 IS NULL OR EXISTS(SELECT 1 FROM revisions WHERE id=?2 AND object_id=o.id)))",
            params![r.target_id, r.pinned_revision],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(invalid(
                "reference target or pinned revision does not match a live object",
            ));
        }
    }
    Ok(())
}

fn save_spans(w: &Write<'_>, revision: &str, refs: &[Reference]) -> Result<()> {
    if !refs.is_empty() {
        let mut stmt = w.db.prepare_cached(
            "INSERT INTO spans(revision_id,start_byte,end_byte,target_id,pinned_revision) VALUES (?1,?2,?3,?4,?5)",
        )?;
        for r in refs {
            stmt.execute(params![
                revision,
                r.start_byte as i64,
                r.end_byte as i64,
                r.target_id,
                r.pinned_revision
            ])?;
        }
    }
    Ok(())
}

fn new_block(
    w: &Write<'_>,
    parent: &str,
    position: i64,
    style: &str,
    text: &str,
    refs: &[Reference],
) -> Result<String> {
    let id = w.create("block", None, Some(text), &json!({"refs":refs}), false)?;
    w.db.execute(
        "INSERT INTO blocks(id,parent_id,position,style) VALUES (?1,?2,?3,?4)",
        params![id, parent, position, style],
    )?;
    save_spans(w, &w.revision(&id)?, refs)?;
    Ok(id)
}

fn revise_block(
    w: &Write<'_>,
    id: &str,
    expected: i64,
    text: &str,
    refs: &[Reference],
) -> Result<()> {
    w.revise(id, expected, None, Some(text), &json!({"refs":refs}))?;
    save_spans(w, &w.revision(id)?, refs)
}

fn owning_note(w: &Write<'_>, start: &str, moving: Option<&str>) -> Result<String> {
    let mut id = start.to_owned();
    let mut seen = HashSet::new();
    let mut stmt = w.db.prepare_cached(
        "SELECT o.kind,b.parent_id FROM objects o LEFT JOIN blocks b ON b.id=o.id
         WHERE o.id=?1 AND o.trash_sequence IS NULL",
    )?;
    loop {
        if moving == Some(id.as_str()) {
            return Err(invalid("cannot move a block beneath itself"));
        }
        let row: Option<(String, Option<String>)> = stmt
            .query_row([&id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        match row {
            Some((kind, _)) if kind == "note" => return Ok(id),
            Some((kind, Some(parent))) if kind == "block" => {
                if !seen.insert(id) {
                    return Err(Error::Corrupt("cycle in block parentage".into()));
                }
                id = parent;
            }
            _ => return Err(invalid("block parent must be a live note or block")),
        }
    }
}

fn child_count(w: &Write<'_>, parent: &str) -> Result<i64> {
    Ok(w.db.query_row(
        "SELECT count(*) FROM blocks WHERE parent_id=?1",
        [parent],
        |r| r.get(0),
    )?)
}

fn check_position(position: i64, last: i64) -> Result<()> {
    if !(0..=last).contains(&position) {
        return Err(invalid("block position is outside the sibling list"));
    }
    Ok(())
}

// Walk toward the vacant slot so the UNIQUE(parent_id, position) key never collides.
fn shift(w: &Write<'_>, parent: &str, start: i64, end: i64, delta: i64) -> Result<()> {
    let mut stmt =
        w.db.prepare_cached("UPDATE blocks SET position=?1+?2 WHERE parent_id=?3 AND position=?1")?;
    let positions = start..end;
    if delta > 0 {
        for pos in positions.rev() {
            stmt.execute(params![pos, delta, parent])?;
        }
    } else {
        for pos in positions {
            stmt.execute(params![pos, delta, parent])?;
        }
    }
    Ok(())
}

fn snapshot(w: &Write<'_>, note: &str) -> Result<Value> {
    let mut stmt = w.db.prepare_cached(
        "WITH RECURSIVE tree(id,parent_id,position,style) AS (
            SELECT id,parent_id,position,style FROM blocks WHERE parent_id=?1
            UNION ALL
            SELECT b.id,b.parent_id,b.position,b.style FROM blocks b JOIN tree t ON b.parent_id=t.id
         )
         SELECT t.id,o.current_revision,t.parent_id,t.position,t.style
         FROM tree t JOIN objects o ON o.id=t.id ORDER BY t.position DESC",
    )?;
    let rows = stmt.query_map([note], SnapshotBlock::from_row)?;
    let mut children: HashMap<String, Vec<SnapshotBlock>> = HashMap::new();
    for row in rows {
        let row = row?;
        children.entry(row.parent_id.clone()).or_default().push(row);
    }
    let mut ordered = Vec::new();
    let mut stack = children.remove(note).unwrap_or_default();
    while let Some(block) = stack.pop() {
        if let Some(descendants) = children.remove(&block.id) {
            stack.extend(descendants);
        }
        ordered.push(block);
    }
    Ok(json!({"blocks": ordered}))
}

struct Current {
    kind: String,
    title: Option<String>,
    content: Option<String>,
    revision_id: String,
    metadata: String,
}

fn current(w: &Write<'_>, id: &str) -> Result<Current> {
    w.db.query_row(
        "SELECT CASE WHEN o.kind='concept' AND (
                    EXISTS(SELECT 1 FROM predicates p WHERE p.id=o.id)
                    OR EXISTS(SELECT 1 FROM relations l WHERE l.id=o.id)
                ) THEN 'internal' ELSE o.kind END,r.title,r.content,r.id,r.metadata
         FROM objects o JOIN revisions r ON r.id=o.current_revision
         WHERE o.id=?1 AND o.trash_sequence IS NULL",
        [id],
        |r| {
            Ok(Current {
                kind: r.get(0)?,
                title: r.get(1)?,
                content: r.get(2)?,
                revision_id: r.get(3)?,
                metadata: r.get(4)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| Error::NotFound("document object not found".into()))
}

fn block_text(current: &Current) -> Result<&str> {
    if current.kind != "block" {
        return Err(invalid("operation requires a block"));
    }
    current
        .content
        .as_deref()
        .ok_or_else(|| Error::Corrupt("block has no content".into()))
}

fn saved_refs(current: &Current) -> Result<Vec<Reference>> {
    #[derive(Deserialize)]
    struct Metadata {
        refs: Vec<Reference>,
    }
    serde_json::from_str::<Metadata>(&current.metadata)
        .map(|m| m.refs)
        .map_err(|_| Error::Corrupt("invalid block reference metadata".into()))
}

fn block_position(w: &Write<'_>, id: &str) -> Result<(String, i64, String)> {
    Ok(w.db.query_row(
        "SELECT parent_id,position,style FROM blocks WHERE id=?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?)
}

fn revise_note(w: &Write<'_>, note: &str, expected: i64) -> Result<()> {
    let old = current(w, note)?;
    w.revise(
        note,
        expected,
        old.title.as_deref(),
        None,
        &snapshot(w, note)?,
    )?;
    Ok(())
}

pub(crate) fn append_note(w: &Write<'_>, id: &str, text: &str) -> Result<Value> {
    if current(w, id)?.kind != "note" {
        return Err(invalid("inbox destination must be a note"));
    }
    let version = w.version(id)?;
    let count = child_count(w, id)?;
    if count == 1 {
        // Keep a single-block document editable by the native text editor.
        let block: String =
            w.db.query_row("SELECT id FROM blocks WHERE parent_id=?1", [id], |row| {
                row.get(0)
            })?;
        let old = current(w, &block)?;
        let previous = block_text(&old)?;
        let combined = if previous.is_empty() {
            text.to_owned()
        } else {
            format!("{previous}\n\n{text}")
        };
        revise_block(w, &block, w.version(&block)?, &combined, &saved_refs(&old)?)?;
    } else {
        new_block(w, id, count, "paragraph", text, &[])?;
    }
    revise_note(w, id, version)?;
    result(w, id)
}

pub(crate) fn create(w: &Write<'_>, input: Value) -> Result<Value> {
    match serde_json::from_value(input)? {
        Create::Note {
            title,
            text,
            mut refs,
        } => {
            let title = title.as_deref().map(title_value).transpose()?;
            validate_refs(w, &text, &mut refs)?;
            let id = w.create("note", title, None, &json!({"blocks":[]}), false)?;
            let block_id = new_block(w, &id, 0, "paragraph", &text, &refs)?;
            let mut out = result(w, &id)?;
            let block_revision_id = w.revision(&block_id)?;
            let metadata = snapshot(w, &id)?;
            // Complete the newly allocated initial revision before it is ever published.
            w.db.execute(
                "UPDATE revisions SET metadata=?1 WHERE id=?2",
                params![metadata.to_string(), out["revision_id"].as_str()],
            )?;
            out["block_id"] = json!(block_id);
            out["block_revision_id"] = json!(block_revision_id);
            Ok(out)
        }
        Create::Block {
            parent_id,
            position,
            expected_version,
            style,
            text,
            mut refs,
        } => {
            let note = owning_note(w, &parent_id, None)?;
            w.require(&note, expected_version)?;
            let count = child_count(w, &parent_id)?;
            check_position(position, count)?;
            validate_refs(w, &text, &mut refs)?;
            shift(w, &parent_id, position, count, 1)?;
            let id = new_block(w, &parent_id, position, style.as_str(), &text, &refs)?;
            revise_note(w, &note, expected_version)?;
            result(w, &id)
        }
        Create::Concept { title } => {
            let id = w.create(
                "concept",
                Some(title_value(&title)?),
                None,
                &json!({}),
                false,
            )?;
            result(w, &id)
        }
    }
}

pub(crate) fn update(w: &Write<'_>, input: Value) -> Result<Value> {
    match serde_json::from_value(input)? {
        Update::Edit {
            id,
            expected_version,
            text,
            title,
            refs,
            note_version,
        } => {
            let old = current(w, &id)?;
            w.require(&id, expected_version)?;
            match old.kind.as_str() {
                "block" => {
                    if title.is_some() || (text.is_none() && refs.is_none()) {
                        return Err(invalid("block edits require text or refs, not a title"));
                    }
                    let note_version =
                        note_version.ok_or_else(|| invalid("block edits require note_version"))?;
                    let note = owning_note(w, &id, None)?;
                    w.require(&note, note_version)?;
                    let previous = block_text(&old)?;
                    let text = text.as_deref().unwrap_or(previous);
                    let refs = match refs {
                        Some(mut refs) => {
                            validate_refs(w, text, &mut refs)?;
                            refs
                        }
                        None => {
                            let refs = saved_refs(&old)?;
                            if text != previous && !refs.is_empty() {
                                return Err(invalid(
                                    "changing referenced block text requires explicit refs",
                                ));
                            }
                            refs
                        }
                    };
                    revise_block(w, &id, expected_version, text, &refs)?;
                    revise_note(w, &note, note_version)?;
                }
                "note" | "concept" => {
                    if text.is_some() || refs.is_some() || note_version.is_some() {
                        return Err(invalid("only title can be edited on a note or concept"));
                    }
                    let title = title
                        .as_deref()
                        .ok_or_else(|| invalid("title is required"))?;
                    let metadata = serde_json::from_str(&old.metadata)?;
                    w.revise(
                        &id,
                        expected_version,
                        Some(title_value(title)?),
                        None,
                        &metadata,
                    )?;
                }
                _ => return Err(invalid("object does not support document edits")),
            }
            result(w, &id)
        }
        Update::Move {
            id,
            expected_version,
            parent_id,
            position,
            from_version,
            to_version,
        } => {
            let old = current(w, &id)?;
            let text = block_text(&old)?;
            w.require(&id, expected_version)?;
            let from_note = owning_note(w, &id, None)?;
            let to_note = owning_note(w, &parent_id, Some(&id))?;
            w.require(&from_note, from_version)?;
            w.require(&to_note, to_version)?;
            let (old_parent, old_pos, _) = block_position(w, &id)?;
            let from_count = child_count(w, &old_parent)?;
            let same_parent = old_parent == parent_id;
            let to_count = if same_parent {
                from_count - 1
            } else {
                child_count(w, &parent_id)?
            };
            check_position(position, to_count)?;
            let metadata = serde_json::from_str(&old.metadata)?;

            if !same_parent || old_pos != position {
                w.db.execute(
                    "UPDATE blocks SET position=?1 WHERE id=?2",
                    params![from_count, id],
                )?;
                shift(w, &old_parent, old_pos + 1, from_count, -1)?;
                shift(w, &parent_id, position, to_count, 1)?;
                w.db.execute(
                    "UPDATE blocks SET parent_id=?1,position=?2 WHERE id=?3",
                    params![parent_id, position, id],
                )?;
            }
            w.revise(&id, expected_version, None, Some(text), &metadata)?;
            w.db.execute(
                "INSERT INTO spans(revision_id,start_byte,end_byte,target_id,pinned_revision)
                 SELECT ?1,start_byte,end_byte,target_id,pinned_revision FROM spans WHERE revision_id=?2",
                params![w.revision(&id)?, old.revision_id],
            )?;
            revise_note(w, &from_note, from_version)?;
            if from_note != to_note {
                revise_note(w, &to_note, to_version)?;
            }
            result(w, &id)
        }
        Update::Split {
            id,
            expected_version,
            note_version,
            at_byte,
        } => {
            let old = current(w, &id)?;
            let text = block_text(&old)?;
            w.require(&id, expected_version)?;
            let note = owning_note(w, &id, None)?;
            w.require(&note, note_version)?;
            if at_byte == 0 || at_byte >= text.len() || !text.is_char_boundary(at_byte) {
                return Err(invalid("split must be at an interior UTF-8 boundary"));
            }
            let mut leading = Vec::new();
            let mut trailing = Vec::new();
            for mut r in saved_refs(&old)? {
                if r.end_byte <= at_byte {
                    leading.push(r);
                } else if r.start_byte >= at_byte {
                    r.start_byte -= at_byte;
                    r.end_byte -= at_byte;
                    trailing.push(r);
                } else {
                    return Err(invalid("split would divide a reference span"));
                }
            }
            let (parent, position, style) = block_position(w, &id)?;
            let count = child_count(w, &parent)?;
            let (head, tail) = text.split_at(at_byte);
            revise_block(w, &id, expected_version, head, &leading)?;
            shift(w, &parent, position + 1, count, 1)?;
            let new_id = new_block(w, &parent, position + 1, &style, tail, &trailing)?;
            revise_note(w, &note, note_version)?;
            let mut out = result(w, &id)?;
            out["block_revision_id"] = json!(w.revision(&new_id)?);
            out["block_id"] = json!(new_id);
            Ok(out)
        }
    }
}
