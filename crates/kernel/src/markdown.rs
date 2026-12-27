use std::{
    collections::{BTreeMap, HashMap},
    fmt::Write as _,
    fs::OpenOptions,
    io::Write as _,
    path::Path,
};

use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use uuid::Uuid;

use crate::{Error, Result};

struct Object {
    kind: String,
    revision: String,
    title: Option<String>,
    content: Option<String>,
    metadata: String,
}

impl Object {
    fn label(&self) -> &str {
        self.title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.kind)
    }
}

struct Target<'a> {
    page: &'a str,
    fragment: bool,
    object: &'a Object,
}

pub(crate) fn render(db: &Connection, root: &Path) -> Result<()> {
    let mut stmt = db.prepare(
        "SELECT o.id,o.kind,r.id,r.title,r.content,coalesce(c.metadata,r.metadata) FROM objects o
         JOIN revisions r ON r.id=o.current_revision LEFT JOIN captures c ON c.id=o.id
         WHERE o.trash_sequence IS NULL
         AND NOT EXISTS (SELECT 1 FROM relations x WHERE x.id=o.id)
         AND (o.kind <> 'concept' OR NOT EXISTS (SELECT 1 FROM predicates x WHERE x.id=o.id))",
    )?;
    let mut objects = BTreeMap::new();
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            Object {
                kind: r.get(1)?,
                revision: r.get(2)?,
                title: r.get(3)?,
                content: r.get(4)?,
                metadata: r.get(5)?,
            },
        ))
    })? {
        let (id, object) = row?;
        check_id(&id)?;
        check_id(&object.revision)?;
        objects.insert(id, object);
    }

    let mut stmt =
        db.prepare("SELECT id,parent_id,style FROM blocks ORDER BY parent_id,position,id")?;
    let mut children = HashMap::<String, Vec<(String, String)>>::new();
    for row in stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
        let (id, parent, style) = row?;
        if objects.contains_key(&id) {
            children.entry(parent).or_default().push((id, style));
        }
    }
    let mut stmt = db.prepare(
        "SELECT m.id,m.conversation_id,m.role,m.ancestor_id,m.gap,m.event_time,m.model,m.entry_id,m.span_json
         FROM messages m JOIN objects o ON o.id=m.id
         ORDER BY m.conversation_id,o.created_sequence,m.id",
    )?;
    let mut messages = HashMap::<String, Vec<Message>>::new();
    for row in stmt.query_map([], |r| {
        Ok((
            r.get(1)?,
            Message {
                id: r.get(0)?,
                role: r.get(2)?,
                ancestor: r.get(3)?,
                gap: r.get(4)?,
                event_time: r.get(5)?,
                model: r.get(6)?,
                entry: r.get(7)?,
                span: r.get(8)?,
            },
        ))
    })? {
        let (conversation, message) = row?;
        if objects.contains_key(&message.id) {
            messages.entry(conversation).or_default().push(message);
        }
    }

    let mut targets = HashMap::new();
    let mut trees = HashMap::new();
    for (id, object) in &objects {
        if matches!(object.kind.as_str(), "block" | "message") {
            continue;
        }
        targets.insert(
            id.as_str(),
            Target {
                page: id,
                fragment: false,
                object,
            },
        );
        if object.kind == "note" {
            let mut tree = Vec::new();
            let mut stack = vec![(id.as_str(), None, 0)];
            while let Some((parent, style, depth)) = stack.pop() {
                if let Some(style) = style {
                    if targets
                        .insert(
                            parent,
                            Target {
                                page: id,
                                fragment: true,
                                object: &objects[parent],
                            },
                        )
                        .is_some()
                    {
                        return Err(Error::Corrupt("invalid Markdown block hierarchy".into()));
                    }
                    tree.push((parent, style, depth));
                }
                if let Some(items) = children.get(parent) {
                    stack.extend(
                        items.iter().rev().map(|(child, style)| {
                            (child.as_str(), Some(style.as_str()), depth + 1)
                        }),
                    );
                }
            }
            trees.insert(id.as_str(), tree);
        } else if object.kind == "conversation"
            && let Some(items) = messages.get(id)
        {
            for message in items {
                targets.insert(
                    &message.id,
                    Target {
                        page: id,
                        fragment: true,
                        object: &objects[&message.id],
                    },
                );
            }
        }
    }

    for (id, object) in &objects {
        if targets
            .get(id.as_str())
            .is_none_or(|target| target.fragment)
        {
            continue;
        }
        let mut out = format!("# {}\n\n", inline(object.label()));
        identity(&mut out, id, object);
        if let Some(content) = object.content.as_deref() {
            out.push_str(&literal(content));
            out.push_str("\n\n");
        }
        locators(db, id, object, &targets, &mut out)?;
        if let Some(tree) = trees.get(id.as_str()) {
            for &(block, style, depth) in tree {
                let object = &objects[block];
                let mut section = String::new();
                identity(&mut section, block, object);
                let content = block_body(db, object, &targets)?;
                let prefix = match style {
                    "heading" => "### ",
                    "list" => "- ",
                    _ => "",
                };
                section.push_str(prefix);
                section.push_str(&content);
                section.push_str("\n\n");
                relations(db, block, &targets, &mut section)?;
                let nesting = "> ".repeat(depth - 1);
                for line in section.lines() {
                    writeln!(out, "{nesting}{line}").unwrap();
                }
                out.push('\n');
            }
        }
        if let Some(items) = messages.get(id) {
            for message in items {
                message.render(db, &objects[&message.id], &targets, &mut out)?;
            }
        }
        relations(db, id, &targets, &mut out)?;
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(root.join(format!("{id}.md")))?
            .write_all(out.as_bytes())?;
    }
    Ok(())
}

fn check_id(id: &str) -> Result<()> {
    if !Uuid::parse_str(id).is_ok_and(|uuid| uuid.get_version_num() == 7 && uuid.to_string() == id)
    {
        return Err(Error::Corrupt(
            "invalid object or revision ID in Markdown export".into(),
        ));
    }
    Ok(())
}

fn identity(out: &mut String, id: &str, object: &Object) {
    writeln!(
        out,
        "<a id=\"{id}\"></a>\n<!-- id: {id}; revision_id: {}; kind: {} -->\n",
        object.revision, object.kind
    )
    .unwrap();
}

// Escape saved plain text, not the Markdown emitted by the renderer.
fn literal(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            ' ' if out.is_empty() || out.ends_with('\n') => out.push_str("&#32;"),
            '\t' => out.push_str("&#9;"),
            '\r' => {}
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '~' | '&' | '|' => {
                out.push('\\');
                out.push(ch);
            }
            '#' | '-' | '+' | '=' if out.is_empty() || out.ends_with('\n') => {
                out.push('\\');
                out.push(ch);
            }
            ch => out.push(ch),
        }
    }
    out
}

fn inline(text: &str) -> String {
    literal(&text.replace(['\r', '\n'], " "))
}

fn reference(
    targets: &HashMap<&str, Target<'_>>,
    id: &str,
    pin: Option<&str>,
    label: Option<&str>,
) -> String {
    let target = targets.get(id);
    let label = inline(
        label
            .or_else(|| target.map(|t| t.object.label()))
            .unwrap_or("Unavailable target"),
    );
    match target {
        Some(t) if pin.is_none_or(|rev| rev == t.object.revision) => {
            let fragment = if t.fragment {
                format!("#{id}")
            } else {
                String::new()
            };
            let link = format!("[{label}]({}.md{fragment})", t.page);
            match pin {
                Some(rev) => format!("{link} (pinned revision {})", inline(rev)),
                None => link,
            }
        }
        Some(_) => format!(
            "{label} (historical pinned revision {}; object {})",
            inline(pin.unwrap()),
            inline(id)
        ),
        None => match pin {
            Some(rev) => format!(
                "{label} (unavailable object {}; pinned revision {})",
                inline(id),
                inline(rev)
            ),
            None => format!("{label} (unavailable object {})", inline(id)),
        },
    }
}

fn block_body(
    db: &Connection,
    object: &Object,
    targets: &HashMap<&str, Target<'_>>,
) -> Result<String> {
    let text = object.content.as_deref().unwrap_or_default();
    let mut stmt = db.prepare_cached(
        "SELECT start_byte,end_byte,target_id,pinned_revision FROM spans WHERE revision_id=?1 ORDER BY start_byte",
    )?;
    let mut rows = stmt.query([&object.revision])?;
    let mut out = String::new();
    let mut previous = 0;
    while let Some(row) = rows.next()? {
        let start: usize = row.get(0)?;
        let end: usize = row.get(1)?;
        let id: String = row.get(2)?;
        let pin: Option<String> = row.get(3)?;
        let before = text.get(previous..start);
        let span = text.get(start..end);
        let (Some(before), Some(span)) = (before, span) else {
            return Err(Error::Corrupt(
                "invalid reference offsets in Markdown export".into(),
            ));
        };
        out.push_str(&literal(before));
        out.push_str(&reference(targets, &id, pin.as_deref(), Some(span)));
        previous = end;
    }
    out.push_str(&literal(&text[previous..]));
    Ok(out)
}

fn locators(
    db: &Connection,
    id: &str,
    object: &Object,
    targets: &HashMap<&str, Target<'_>>,
    out: &mut String,
) -> Result<()> {
    let mut revision = object.revision.clone();
    if object.kind == "excerpt" {
        let (source, pinned, metadata, selector, verified): (String, String, String, String, bool) =
            db.query_row(
                "SELECT r.object_id,r.id,r.metadata,a.selector_json,a.verified FROM anchors a
             JOIN revisions r ON r.id=a.target_revision WHERE a.id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )?;
        writeln!(
            out,
            "Source: {}\n",
            reference(targets, &source, Some(&pinned), None)
        )
        .unwrap();
        if !targets.contains_key(source.as_str()) {
            return Ok(());
        }
        let selector: Value = serde_json::from_str(&selector)?;
        field(out, "Selector", &selector);
        if !verified {
            out.push_str("Locator is unverified.\n\n");
        }
        let metadata: Value = serde_json::from_str(&metadata)?;
        source_url(out, &metadata["url"]);
        revision = pinned;
    } else if matches!(object.kind.as_str(), "source" | "capture") {
        let metadata: Value = serde_json::from_str(&object.metadata)?;
        source_url(out, &metadata["url"]);
        field(out, "Selector", &metadata["selector"]);
        field(out, "Reading context", &metadata["reading_context"]);
        if let Some(parent) = metadata["derived_from"].as_str() {
            writeln!(
                out,
                "Derived from: {}\n",
                reference(targets, parent, None, None)
            )
            .unwrap();
        }
    }
    let mut stmt = db.prepare_cached(
        "SELECT digest FROM revision_assets WHERE revision_id=?1 ORDER BY digest",
    )?;
    let mut rows = stmt.query([revision])?;
    while let Some(row) = rows.next()? {
        asset(out, &row.get::<_, String>(0)?, "Attachment")?;
    }
    if object.kind == "capture" {
        let mut stmt = db.prepare_cached(
            "SELECT digest,role FROM capture_assets WHERE capture_id=?1 ORDER BY position",
        )?;
        let mut rows = stmt.query([id])?;
        while let Some(row) = rows.next()? {
            asset(out, &row.get::<_, String>(0)?, &row.get::<_, String>(1)?)?;
        }
    }
    if object.kind == "conversation" {
        let origin = db
            .query_row(
                "SELECT host,profile,session_id FROM conversations WHERE id=?1",
                [id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()?;
        if let Some((host, profile, session)) = origin {
            writeln!(
                out,
                "Host: {} · Profile: {} · Session: {}\n",
                inline(&host),
                inline(&profile),
                inline(&session)
            )
            .unwrap();
        }
    }
    Ok(())
}

fn source_url(out: &mut String, value: &Value) {
    let Some(url) = value.as_str() else { return };
    if (url.starts_with("https://") || url.starts_with("http://"))
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '\\'))
    {
        writeln!(out, "URL: <{url}>\n").unwrap();
    } else {
        writeln!(out, "URL: {}\n", inline(url)).unwrap();
    }
}

fn field(out: &mut String, label: &str, value: &Value) {
    if let Some(text) = value.as_str() {
        writeln!(out, "{label}: {}\n", inline(text)).unwrap();
    } else if !value.is_null() {
        writeln!(out, "{label}: {}\n", inline(&value.to_string())).unwrap();
    }
}

fn asset(out: &mut String, digest: &str, role: &str) -> Result<()> {
    if digest.len() != 64
        || !digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(Error::Corrupt(
            "invalid asset digest in Markdown export".into(),
        ));
    }
    writeln!(out, "[{}](assets/{digest})\n", inline(role)).unwrap();
    Ok(())
}

fn relations(
    db: &Connection,
    id: &str,
    targets: &HashMap<&str, Target<'_>>,
    out: &mut String,
) -> Result<()> {
    let mut stmt = db.prepare_cached(
        "SELECT p.label,r.target FROM relations r JOIN predicates p ON p.key=r.predicate
         JOIN objects o ON o.id=r.id WHERE r.subject=?1 AND r.review_state='accepted'
         AND r.retired_sequence IS NULL AND o.trash_sequence IS NULL ORDER BY r.id",
    )?;
    let mut rows = stmt.query([id])?;
    while let Some(row) = rows.next()? {
        let label: String = row.get(0)?;
        let target: String = row.get(1)?;
        writeln!(
            out,
            "- {}: {}",
            inline(&label),
            reference(targets, &target, None, None)
        )
        .unwrap();
    }
    out.push('\n');
    Ok(())
}

struct Message {
    id: String,
    role: String,
    ancestor: Option<String>,
    gap: bool,
    event_time: Option<String>,
    model: Option<String>,
    entry: String,
    span: Option<String>,
}

impl Message {
    fn render(
        &self,
        db: &Connection,
        object: &Object,
        targets: &HashMap<&str, Target<'_>>,
        out: &mut String,
    ) -> Result<()> {
        writeln!(out, "## {}\n", inline(&self.role)).unwrap();
        identity(out, &self.id, object);
        writeln!(out, "Entry: {}\n", inline(&self.entry)).unwrap();
        if let Some(span) = &self.span {
            field(out, "Selected span", &serde_json::from_str(span)?);
        }
        if let Some(ancestor) = &self.ancestor {
            writeln!(
                out,
                "Captured ancestor: {}\n",
                reference(targets, ancestor, None, Some("Earlier message"))
            )
            .unwrap();
        }
        if self.gap {
            out.push_str("Gap: intervening messages were not captured.\n\n");
        }
        if let Some(event_time) = &self.event_time {
            writeln!(out, "Event time: {}\n", inline(event_time)).unwrap();
        }
        if let Some(model) = &self.model {
            writeln!(out, "Model: {}\n", inline(model)).unwrap();
        }
        if let Some(content) = &object.content {
            writeln!(out, "{}\n", literal(content)).unwrap();
        }
        relations(db, &self.id, targets, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_with_a_seeded_predicate_id_exports_original_assets() {
        let temp = tempfile::tempdir().unwrap();
        let mut library = crate::Library::init(temp.path().join("library")).unwrap();
        let capture =
            crate::CaptureManifest::parse(include_str!("../../../fixtures/capture-media-v1.json"))
                .unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/media");
        let originals = [fixtures.join("photo.png"), fixtures.join("audio.wav")];
        library.save_capture(&capture, &originals, "media").unwrap();

        let export = temp.path().join("markdown");
        library.export(&export, true).unwrap();
        let page = std::fs::read_to_string(export.join(format!("{}.md", capture.id))).unwrap();
        assert!(page.contains("; kind: capture -->"));
        for (asset, original) in capture.assets.iter().zip(originals) {
            let path = format!("assets/{}", asset.digest);
            assert!(page.contains(&format!("[{}]({path})", asset.role)));
            assert_eq!(
                std::fs::read(export.join(path)).unwrap(),
                std::fs::read(original).unwrap()
            );
        }
    }

    #[test]
    fn a_moved_blocks_live_link_and_historical_pin_do_not_point_to_the_same_passage() {
        let block = Object {
            kind: "block".into(),
            revision: "rev-current".into(),
            title: None,
            content: Some("Replacement text".into()),
            metadata: "{}".into(),
        };
        let targets = HashMap::from([(
            "block-id",
            Target {
                page: "new-note",
                fragment: true,
                object: &block,
            },
        )]);
        assert_eq!(
            reference(&targets, "block-id", None, Some("See [passage]")),
            "[See \\[passage\\]](new-note.md#block-id)"
        );
        let pinned = reference(&targets, "block-id", Some("rev-old"), Some("Original"));
        assert_eq!(
            pinned,
            "Original (historical pinned revision rev-old; object block-id)"
        );
    }
}
