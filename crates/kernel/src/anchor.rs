use crate::{
    Error, Result, assets, capture,
    knowledge::{Write, invalid, uid},
};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceInput {
    media_kind: Option<String>,
    url: Option<String>,
    text: Option<String>,
    title: Option<String>,
    asset_digest: Option<String>,
}

impl SourceInput {
    fn validate_media_kind(&self) -> Result<()> {
        if self
            .media_kind
            .as_deref()
            .is_some_and(|kind| kind.trim().is_empty())
        {
            return Err(invalid("media_kind must not be blank"));
        }
        Ok(())
    }
}

// Flattening with deny_unknown_fields is not supported by serde. Keep the
// source fields at the wire level and decode them separately from the command.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Create {
    Source {
        selector: Option<Value>,
        comment: Option<String>,
    },
    Excerpt {
        target_revision: String,
        selector: Value,
        comment: Option<String>,
    },
    Promote {
        capture_id: String,
        selectors: Vec<Value>,
    },
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Update {
    ReviseSource { id: String, expected_version: i64 },
}

fn source_input(input: &mut Value, fields: &[&str]) -> Result<SourceInput> {
    let object = input
        .as_object_mut()
        .ok_or_else(|| invalid("expected an object"))?;
    let mut source = serde_json::Map::new();
    for &field in fields {
        if let Some(value) = object.remove(field) {
            source.insert(field.to_owned(), value);
        }
    }
    Ok(serde_json::from_value(Value::Object(source))?)
}

pub(crate) fn validate_selector(selector: &Value, text: Option<&str>) -> Result<bool> {
    capture::validate_selector(selector)?;
    if selector["kind"] != "text" {
        return Ok(true);
    }
    let Some(text) = text else { return Ok(false) };
    let offset = |key: &str| selector[key].as_u64().and_then(|n| usize::try_from(n).ok());
    let start =
        offset("start_byte").ok_or_else(|| invalid("text selector offset exceeds saved text"))?;
    let end =
        offset("end_byte").ok_or_else(|| invalid("text selector offset exceeds saved text"))?;
    let matches = text.get(start..end) == selector["quote"].as_str()
        && selector["prefix"]
            .as_str()
            .is_none_or(|prefix| text[..start].ends_with(prefix))
        && selector["suffix"]
            .as_str()
            .is_none_or(|suffix| text[end..].starts_with(suffix));
    if !matches {
        return Err(invalid(
            "text selector does not match saved text at UTF-8 boundaries",
        ));
    }
    Ok(true)
}

fn url_identity(original: &str) -> Result<String> {
    let mut url = Url::parse(original).map_err(|_| invalid("source URL must be absolute"))?;
    if original.trim() != original
        || original.chars().any(char::is_control)
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid(
            "source URL must not include whitespace, controls or credentials",
        ));
    }
    if matches!(url.scheme(), "http" | "https") {
        match url.host_str() {
            Some("youtube.com" | "www.youtube.com" | "m.youtube.com" | "youtu.be") => {
                if let Some(query) = url.query() {
                    // Keep the spelling and ordering of every non-time parameter.
                    let mut kept = Vec::new();
                    let mut stripped = false;
                    for pair in query.split('&') {
                        let key = pair.split_once('=').map_or(pair, |(key, _)| key);
                        if matches!(key, "t" | "start" | "time_continue") {
                            stripped = true;
                        } else {
                            kept.push(pair);
                        }
                    }
                    if stripped {
                        let query = (!kept.is_empty()).then(|| kept.join("&"));
                        url.set_query(query.as_deref());
                    }
                }
                strip_time_fragment(&mut url);
            }
            Some("vimeo.com" | "www.vimeo.com" | "player.vimeo.com") => {
                strip_time_fragment(&mut url)
            }
            _ => {}
        }
    }
    Ok(format!("url:{url}"))
}

fn strip_time_fragment(url: &mut Url) {
    if url
        .fragment()
        .and_then(|fragment| fragment.strip_prefix("t="))
        .is_some_and(|time| {
            time.bytes().any(|b| b.is_ascii_digit())
                && time
                    .bytes()
                    .all(|b| b.is_ascii_digit() || b"hms.".contains(&b))
        })
    {
        url.set_fragment(None);
    }
}

pub(crate) fn identity(url: Option<&str>, digests: &[String]) -> Result<Option<String>> {
    match url {
        Some(url) => url_identity(url).map(Some),
        None if !digests.is_empty() => Ok(Some(format!("asset:{}", digests.join(",")))),
        None => Ok(None),
    }
}

fn asset_media(w: &Write<'_>, digest: &str) -> Result<String> {
    assets::check_digest(digest)?;
    w.db.query_row(
        "SELECT media_type FROM assets WHERE digest=?1",
        [digest],
        |row| row.get(0),
    )
    .optional()?
    .ok_or_else(|| Error::NotFound("asset not found".into()))
}

fn revision_assets(w: &Write<'_>, revision: &str) -> Result<Vec<String>> {
    let mut query =
        w.db.prepare("SELECT digest FROM revision_assets WHERE revision_id=?1 ORDER BY digest")?;
    Ok(query
        .query_map([revision], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

fn attach(w: &Write<'_>, revision: &str, digests: &[String]) -> Result<()> {
    if !digests.is_empty() {
        let mut query =
            w.db.prepare("INSERT INTO revision_assets(revision_id,digest) VALUES (?1,?2)")?;
        for digest in digests {
            query.execute(params![revision, digest])?;
        }
    }
    Ok(())
}

struct Revision {
    id: String,
    title: Option<String>,
    text: Option<String>,
    metadata: Value,
}

fn current_source(w: &Write<'_>, id: &str) -> Result<Revision> {
    let (id, title, text, metadata): (_, _, _, String) =
        w.db.query_row(
            "SELECT r.id,r.title,r.content,r.metadata FROM sources s JOIN objects o ON o.id=s.id
         JOIN revisions r ON r.id=o.current_revision WHERE s.id=?1 AND o.trash_sequence IS NULL",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| Error::NotFound("source not found".into()))?;
    Ok(Revision {
        id,
        title,
        text,
        metadata: serde_json::from_str(&metadata)?,
    })
}

fn mark_provenance(metadata: &mut Value, capture_id: &str) {
    match metadata["derived_from"].as_str() {
        None => metadata["derived_from"] = json!(capture_id),
        Some(first) if first != capture_id => {
            if !metadata["capture_ids"].is_array() {
                metadata["capture_ids"] = json!([first]);
            }
            let ids = metadata["capture_ids"].as_array_mut().unwrap();
            if !ids.iter().any(|id| id == capture_id) {
                ids.push(json!(capture_id));
            }
        }
        Some(_) => {}
    }
}

fn save_source(
    w: &Write<'_>,
    input: &SourceInput,
    mut digests: Vec<String>,
    capture_id: Option<&str>,
    comment: Option<&str>,
) -> Result<(String, String)> {
    let explicit_media = input
        .asset_digest
        .as_deref()
        .map(|digest| asset_media(w, digest))
        .transpose()?;
    if let Some(digest) = &input.asset_digest {
        digests.push(digest.clone());
        digests.sort_unstable();
        digests.dedup();
    }
    input.validate_media_kind()?;
    if input.url.is_none()
        && digests.is_empty()
        && input.text.as_deref().is_none_or(|s| s.trim().is_empty())
    {
        return Err(invalid("source requires a URL, asset or text"));
    }
    let key =
        identity(input.url.as_deref(), &digests)?.unwrap_or_else(|| format!("local:{}", uid()));
    let existing: Option<(String, String)> =
        w.db.query_row(
            "SELECT id,media_kind FROM sources WHERE identity_key=?1",
            [&key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((id, media_kind)) = existing {
        let previous = current_source(w, &id)?;
        let title = previous.title.as_deref();
        let text = previous.text.as_deref();
        if input
            .title
            .as_deref()
            .is_some_and(|value| Some(value) != title)
            || input
                .text
                .as_deref()
                .is_some_and(|value| Some(value) != text)
            || input
                .media_kind
                .as_deref()
                .is_some_and(|value| value != media_kind.as_str())
        {
            return Err(Error::Conflict(
                "source content or media kind differs; use revise_source".into(),
            ));
        }
        let old_digests = revision_assets(w, &previous.id)?;
        digests.extend(old_digests.iter().cloned());
        digests.sort_unstable();
        digests.dedup();
        let mut metadata = previous.metadata.clone();
        if let Some(capture_id) = capture_id {
            mark_provenance(&mut metadata, capture_id);
        }
        if let Some(comment) = comment {
            match metadata["comment"].as_str() {
                None => metadata["comment"] = json!(comment),
                Some(first) if first != comment => {
                    if !metadata["comments"].is_array() {
                        metadata["comments"] = json!([first]);
                    }
                    let comments = metadata["comments"].as_array_mut().unwrap();
                    if !comments.iter().any(|saved| saved == comment) {
                        comments.push(json!(comment));
                    }
                }
                Some(_) => {}
            }
        }
        if digests == old_digests && metadata == previous.metadata {
            return Ok((id, previous.id));
        }
        w.revise(&id, w.version(&id)?, title, text, &metadata)?;
        let revision = w.revision(&id)?;
        attach(w, &revision, &digests)?;
        return Ok((id, revision));
    }
    let media = match (input.media_kind.as_deref(), digests.as_slice()) {
        (Some(kind), _) => kind.to_owned(),
        (None, [digest]) => match explicit_media {
            Some(kind) => kind,
            None => asset_media(w, digest)?,
        },
        (None, [_, _, ..]) => "mixed".to_owned(),
        (None, []) if input.url.is_some() => "web".to_owned(),
        (None, []) => "text".to_owned(),
    };
    let mut metadata = json!({});
    if let Some(url) = &input.url {
        metadata["url"] = json!(url);
    }
    if let Some(capture_id) = capture_id {
        mark_provenance(&mut metadata, capture_id);
    }
    if let Some(comment) = comment {
        metadata["comment"] = json!(comment);
    }
    let id = w.create(
        "source",
        input.title.as_deref(),
        input.text.as_deref(),
        &metadata,
        true,
    )?;
    w.db.execute(
        "INSERT INTO sources(id,media_kind,identity_key) VALUES (?1,?2,?3)",
        params![id, media, key],
    )?;
    let revision = w.revision(&id)?;
    attach(w, &revision, &digests)?;
    Ok((id, revision))
}

fn excerpt(
    w: &Write<'_>,
    target: &str,
    selector: &Value,
    comment: Option<&str>,
    url: Option<&str>,
    capture_id: Option<&str>,
) -> Result<String> {
    let text: Option<String> =
        w.db.query_row(
            "SELECT r.content FROM revisions r JOIN objects o ON o.id=r.object_id
         WHERE r.id=?1 AND o.trash_sequence IS NULL",
            [target],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| Error::NotFound("anchor target revision not found".into()))?;
    let verified = validate_selector(selector, text.as_deref())?;
    let quote = selector["quote"].as_str();
    let annotated = comment
        .zip(quote)
        .map(|(comment, quote)| format!("{comment}\n\n{quote}"));
    let mut metadata = json!({});
    if let Some(url) = url {
        metadata["url"] = json!(url);
    }
    if let Some(capture_id) = capture_id {
        mark_provenance(&mut metadata, capture_id);
    }
    if let Some(comment) = comment {
        metadata["comment"] = json!(comment);
    }
    let id = w.create(
        "excerpt",
        None,
        annotated.as_deref().or(comment).or(quote),
        &metadata,
        true,
    )?;
    w.db.execute(
        "INSERT INTO anchors(id,target_revision,selector_json,verified) VALUES (?1,?2,?3,?4)",
        params![id, target, selector.to_string(), verified],
    )?;
    Ok(id)
}

pub(crate) fn create(w: &Write<'_>, mut input: Value) -> Result<Value> {
    let source = if matches!(input["kind"].as_str(), Some("source" | "promote")) {
        source_input(
            &mut input,
            &["media_kind", "url", "text", "title", "asset_digest"],
        )?
    } else {
        SourceInput::default()
    };
    match serde_json::from_value(input)? {
        Create::Source { selector, comment } => {
            let (source_id, source_revision) = save_source(
                w,
                &source,
                Vec::new(),
                None,
                if selector.is_none() {
                    comment.as_deref()
                } else {
                    None
                },
            )?;
            if let Some(selector) = selector {
                let id = excerpt(
                    w,
                    &source_revision,
                    &selector,
                    comment.as_deref(),
                    source.url.as_deref(),
                    None,
                )?;
                Ok(
                    json!({"id":id,"version":1,"revision_id":w.revision(&id)?,"source_id":source_id,
                    "source_revision":source_revision,"excerpt_id":id,"inbox_root":id}),
                )
            } else {
                Ok(
                    json!({"id":source_id,"version":w.version(&source_id)?,"revision_id":source_revision,
                    "source_id":source_id,"source_revision":source_revision,"inbox_root":source_id}),
                )
            }
        }
        Create::Excerpt {
            target_revision,
            selector,
            comment,
        } => {
            let id = excerpt(
                w,
                &target_revision,
                &selector,
                comment.as_deref(),
                None,
                None,
            )?;
            Ok(json!({"id":id,"version":1,"revision_id":w.revision(&id)?,"inbox_root":id}))
        }
        Create::Promote {
            capture_id,
            selectors,
        } => {
            if selectors.is_empty() {
                return Err(invalid("promotion requires at least one selector"));
            }
            let raw: String =
                w.db.query_row(
                    "SELECT c.metadata FROM captures c JOIN objects o ON o.id=c.id
                 WHERE c.id=?1 AND o.trash_sequence IS NULL",
                    [&capture_id],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or_else(|| Error::NotFound("capture not found".into()))?;
            let metadata: Value = serde_json::from_str(&raw)?;
            let mut query = w.db.prepare(
                "SELECT DISTINCT digest FROM capture_assets WHERE capture_id=?1 ORDER BY digest",
            )?;
            let digests: Vec<String> = query
                .query_map([&capture_id], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let comment = metadata["comment"].as_str();
            let mut source = source;
            if source.url.is_none() {
                source.url = metadata["url"].as_str().map(str::to_owned);
            }
            if source.text.is_none()
                && source.url.is_none()
                && digests.is_empty()
                && source.asset_digest.is_none()
            {
                source.text = comment.map(str::to_owned);
            }
            let (id, revision) = save_source(w, &source, digests, Some(&capture_id), None)?;
            let excerpt_ids = selectors
                .iter()
                .map(|selector| {
                    excerpt(
                        w,
                        &revision,
                        selector,
                        comment,
                        source.url.as_deref(),
                        Some(&capture_id),
                    )
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(
                json!({"id":id,"version":w.version(&id)?,"revision_id":revision,"source_id":id,
                "source_revision":revision,"excerpt_ids":excerpt_ids,"inbox_root":id}),
            )
        }
    }
}

pub(crate) fn update(w: &Write<'_>, mut input: Value) -> Result<Value> {
    let patch = source_input(
        &mut input,
        &["media_kind", "url", "text", "title", "asset_digest"],
    )?;
    patch.validate_media_kind()?;
    let Update::ReviseSource {
        id,
        expected_version,
    } = serde_json::from_value(input)?;
    let current = current_source(w, &id)?;
    w.require(&id, expected_version)?;
    let mut metadata = current.metadata;
    if let Some(url) = &patch.url {
        metadata["url"] = json!(url);
    }
    let digests = match patch.asset_digest {
        Some(digest) => {
            asset_media(w, &digest)?;
            vec![digest]
        }
        None => revision_assets(w, &current.id)?,
    };
    if let Some(key) = identity(metadata["url"].as_str(), &digests)? {
        let collision: bool = w.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sources WHERE identity_key=?1 AND id<>?2)",
            params![key, id],
            |row| row.get(0),
        )?;
        if collision {
            return Err(Error::Conflict(
                "source identity already belongs to another source".into(),
            ));
        }
        w.db.execute(
            "UPDATE sources SET identity_key=?1 WHERE id=?2",
            params![key, id],
        )?;
    }
    if let Some(media_kind) = &patch.media_kind {
        w.db.execute(
            "UPDATE sources SET media_kind=?1 WHERE id=?2",
            params![media_kind, id],
        )?;
    }
    let version = w.revise(
        &id,
        expected_version,
        patch.title.as_deref().or(current.title.as_deref()),
        patch.text.as_deref().or(current.text.as_deref()),
        &metadata,
    )?;
    let revision_id = w.revision(&id)?;
    attach(w, &revision_id, &digests)?;
    Ok(
        json!({"id":id,"version":version,"revision_id":revision_id,"source_id":id,"source_revision":revision_id}),
    )
}
