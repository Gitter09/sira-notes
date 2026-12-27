use std::collections::{HashMap, HashSet};

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::{
    Error, Result,
    knowledge::{Write, invalid, uid},
    relation,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Capture {
    kind: String,
    host: String,
    profile: String,
    session_id: String,
    messages: Vec<Message>,
    #[serde(default)]
    links: Vec<Link>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Message {
    entry_id: String,
    parent_key: Option<String>,
    role: Role,
    text: String,
    event_time: Option<String>,
    gap: bool,
    model: Option<String>,
    selection_key: Option<String>,
    span: Option<Span>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Role {
    User,
    Assistant,
}

impl Role {
    fn name(&self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Span {
    start_byte: u64,
    end_byte: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    index: usize,
    target: String,
    predicate: String,
}

pub(crate) fn capture(w: &Write<'_>, input: Value) -> Result<Value> {
    let input: Capture = serde_json::from_value(input)
        .map_err(|_| invalid("invalid conversation capture fields"))?;
    validate(&input)?;

    let id =
        w.db.query_row(
            "SELECT id FROM conversations WHERE host = ?1 AND profile = ?2 AND session_id = ?3",
            params![input.host, input.profile, input.session_id],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    let existing = id.is_some();
    let id = match id {
        Some(id) => id,
        None => {
            let id = w.create("conversation", None, None, &json!({}), true)?;
            w.db.execute(
                "INSERT INTO conversations (id, host, profile, session_id) VALUES (?1, ?2, ?3, ?4)",
                params![id, input.host, input.profile, input.session_id],
            )?;
            id
        }
    };
    let namespace = serde_json::to_string(&[&input.profile, &input.session_id])?;
    let mut message_ids = Vec::with_capacity(input.messages.len());
    let mut added = false;
    for message in &input.messages {
        let (message_id, created) = save_message(
            w,
            &input,
            &id,
            &namespace,
            message,
            message_ids.last().map(String::as_str),
        )?;
        message_ids.push(message_id);
        added |= created;
    }
    let mut version = w.version(&id)?;
    if existing && added {
        version = w.revise(&id, version, None, None, &json!({}))?;
    }
    for link in &input.links {
        relation::relate(
            w,
            json!({
                "subject": message_ids[link.index], "target": link.target, "predicate": link.predicate,
                "review_state": if w.human { "accepted" } else { "proposed" }
            }),
        )?;
    }
    Ok(json!({
        "id": id, "conversation_id": id, "inbox_root": id, "version": version,
        "revision_id": w.revision(&id)?, "message_ids": message_ids,
    }))
}

fn validate(input: &Capture) -> Result<()> {
    fn blank(value: &str) -> bool {
        value.trim().is_empty()
    }
    if input.kind != "conversation"
        || [&input.host, &input.profile, &input.session_id]
            .iter()
            .any(|s| blank(s))
        || input.messages.is_empty()
    {
        return Err(invalid(
            "conversation origin and selected messages are required",
        ));
    }
    let mut positions = HashMap::with_capacity(input.messages.len());
    let mut parents = HashSet::new();
    for (index, message) in input.messages.iter().enumerate() {
        if blank(&message.entry_id)
            || blank(&message.text)
            || message
                .parent_key
                .as_deref()
                .is_some_and(|key| blank(key) || !parents.insert(key))
            || message.model.as_deref().is_some_and(blank)
            || positions.insert(message.entry_id.as_str(), index).is_some()
        {
            return Err(invalid("invalid selected conversation message"));
        }
        if let Some(event_time) = &message.event_time {
            OffsetDateTime::parse(event_time, &Rfc3339)
                .map_err(|_| invalid("invalid message event time"))?;
        }
        match (&message.selection_key, &message.span) {
            (None, None) => {}
            (Some(key), Some(span)) if !blank(key) && span.start_byte < span.end_byte => {}
            _ => {
                return Err(invalid(
                    "partial selections require a nonempty key and an increasing byte span",
                ));
            }
        }
    }
    for (index, message) in input.messages.iter().enumerate() {
        let previous = index
            .checked_sub(1)
            .map(|i| input.messages[i].entry_id.as_str());
        let parent = message.parent_key.as_deref();
        if (message.gap != (parent != previous))
            || parent
                .and_then(|key| positions.get(key))
                .is_some_and(|&i| Some(i) != index.checked_sub(1))
            || (index > 0 && parent.is_none())
        {
            return Err(invalid(
                "messages must describe one ordered branch with explicit gaps",
            ));
        }
    }
    if input
        .links
        .iter()
        .any(|link| link.index >= input.messages.len())
    {
        return Err(invalid(
            "conversation link index is outside the selected messages",
        ));
    }
    Ok(())
}

fn save_message(
    w: &Write<'_>,
    input: &Capture,
    conversation: &str,
    namespace: &str,
    message: &Message,
    previous: Option<&str>,
) -> Result<(String, bool)> {
    let selection = message.selection_key.as_deref().unwrap_or_default();
    let role = message.role.name();
    let stored =
        w.db.query_row(
            "SELECT m.id, (m.parent_key IS ?4 AND m.role = ?5 AND m.event_time IS ?6
            AND m.model IS ?7 AND r.content IS ?8), m.span_json
         FROM messages m JOIN revisions r ON r.object_id = m.id AND r.version = 1
         WHERE m.conversation_id = ?1 AND m.entry_id = ?2 AND m.selection_key = ?3",
            params![
                conversation,
                message.entry_id,
                selection,
                message.parent_key,
                role,
                message.event_time,
                message.model,
                message.text
            ],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, bool>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .optional()?;
    if let Some((id, same, stored_span)) = stored {
        // Gap and captured ancestry describe the selection, not the source entry's identity.
        let stored_span = stored_span
            .as_deref()
            .map(serde_json::from_str::<Span>)
            .transpose()?;
        if !same || stored_span.as_ref() != message.span.as_ref() {
            return Err(Error::Conflict(
                "conversation message identity already has different content or provenance".into(),
            ));
        }
        return Ok((id, false));
    }

    let external = message
        .selection_key
        .as_ref()
        .map(|key| serde_json::to_string(&[&message.entry_id, key]))
        .transpose()?;
    let external = external.as_deref().unwrap_or(&message.entry_id);
    let existing: bool = w.db.query_row(
        "SELECT EXISTS(SELECT 1 FROM external_refs WHERE adapter = ?1 AND origin_namespace = ?2 AND external_id = ?3)",
        params![input.host, namespace, external], |row| row.get(0),
    )?;
    if existing {
        return Err(Error::Conflict(
            "conversation external identity already mapped".into(),
        ));
    }

    // Prefer an exact known immediate parent to the earlier selected ancestor across a gap.
    let immediate = if message.gap && message.parent_key.is_some() {
        w.db.query_row(
            "SELECT m.id FROM messages m JOIN objects o ON o.id = m.id
             WHERE m.conversation_id = ?1 AND m.entry_id = ?2 AND m.selection_key = '' AND o.trash_sequence IS NULL",
            params![conversation, message.parent_key], |row| row.get::<_, String>(0),
        ).optional()?
    } else {
        None
    };
    let ancestor = immediate.as_deref().or(previous);
    let span = message
        .span
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    let actor = message_actor(w, input, message)?;
    let authored = Write {
        db: w.db,
        seq: w.seq,
        actor: &actor,
        human: false,
    };
    let id = authored.create("message", None, Some(&message.text), &json!({}), false)?;
    w.db.execute(
        "INSERT INTO messages (id, conversation_id, entry_id, selection_key, parent_key, ancestor_id, role, event_time, gap, model, span_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![id, conversation, message.entry_id, selection, message.parent_key, ancestor,
            role, message.event_time, message.gap, message.model, span],
    )?;
    w.db.execute(
        "INSERT INTO external_refs (adapter, origin_namespace, external_id, object_id) VALUES (?1, ?2, ?3, ?4)",
        params![input.host, namespace, external, id],
    )?;
    Ok((id, true))
}

fn message_actor(w: &Write<'_>, input: &Capture, message: &Message) -> Result<String> {
    let (kind, label, model) = match message.role {
        Role::User => ("human", input.profile.as_str(), None),
        Role::Assistant => {
            let model = message.model.as_deref();
            ("model", model.unwrap_or("Assistant"), model)
        }
    };
    let existing = w.db.query_row(
        "SELECT id FROM actors WHERE kind = ?1 AND display_label = ?2 AND provider = ?3 AND model IS ?4 ORDER BY id LIMIT 1",
        params![kind, label, input.host, model], |row| row.get::<_, String>(0),
    ).optional()?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let id = uid();
    w.db.execute(
        "INSERT INTO actors (id, kind, display_label, provider, model) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, kind, label, input.host, model],
    )?;
    Ok(id)
}
