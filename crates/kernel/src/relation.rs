use crate::knowledge::{Write, invalid};
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Capture,
    Note,
    Block,
    Concept,
    Source,
    Excerpt,
    Conversation,
    Message,
    Diagram,
    Collection,
    Board,
    Predicate,
    Relation,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Capture => "capture",
            Self::Note => "note",
            Self::Block => "block",
            Self::Concept => "concept",
            Self::Source => "source",
            Self::Excerpt => "excerpt",
            Self::Conversation => "conversation",
            Self::Message => "message",
            Self::Diagram => "diagram",
            Self::Collection => "collection",
            Self::Board => "board",
            Self::Predicate => "predicate",
            Self::Relation => "relation",
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Create {
    Predicate {
        key: String,
        label: String,
        inverse_label: String,
        #[serde(default)]
        symmetric: bool,
        subject_kind: Option<Kind>,
        target_kind: Option<Kind>,
    },
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Review {
    Accepted,
    Proposed,
}

impl Review {
    fn name(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Proposed => "proposed",
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Stance {
    Supports,
    Challenges,
    Contextualizes,
}

impl Stance {
    fn name(self) -> &'static str {
        match self {
            Self::Supports => "supports",
            Self::Challenges => "challenges",
            Self::Contextualizes => "contextualizes",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
    revision_id: String,
    stance: Stance,
    excerpt_id: Option<String>,
}

// Option<Value>'s normal deserializer treats explicit null as absent.
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Relate {
    subject: String,
    predicate: String,
    target: String,
    #[serde(default, deserialize_with = "present")]
    qualifiers: Option<Value>,
    valid_from: Option<String>,
    valid_to: Option<String>,
    #[serde(default)]
    evidence: Vec<Evidence>,
    review_state: Option<Review>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Update {
    Accept {
        id: String,
        expected_version: i64,
    },
    Retire {
        id: String,
        expected_version: i64,
    },
    Correct {
        id: String,
        expected_version: i64,
        replacement: Relate,
    },
}

fn conflict(message: &str) -> Error {
    Error::Conflict(message.into())
}

fn result(w: &Write<'_>, id: &str) -> Result<Value> {
    Ok(json!({"id": id, "version": w.version(id)?, "revision_id": w.revision(id)?}))
}

pub(crate) fn create(w: &Write<'_>, input: Value) -> Result<Value> {
    let Create::Predicate {
        key,
        label,
        inverse_label,
        symmetric,
        subject_kind,
        target_kind,
    } = serde_json::from_value(input)?;
    if [&key, &label, &inverse_label]
        .iter()
        .any(|s| s.trim().is_empty())
    {
        return Err(invalid("predicate key and labels must not be blank"));
    }
    if w.db.query_row(
        "SELECT EXISTS(SELECT 1 FROM predicates WHERE key=?1)",
        [&key],
        |r| r.get::<_, bool>(0),
    )? {
        return Err(conflict("predicate key already exists"));
    }
    let subject_kind = subject_kind.map(Kind::name);
    let target_kind = target_kind.map(Kind::name);
    let metadata = json!({"key":key,"label":label,"inverse_label":inverse_label,
        "symmetric":symmetric,"subject_kind":subject_kind,"target_kind":target_kind});
    let id = w.create("predicate", Some(&label), None, &metadata, false)?;
    w.db.execute(
        "INSERT INTO predicates(id,key,label,inverse_label,symmetric,subject_kind,target_kind)
                  VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![
            id,
            key,
            label,
            inverse_label,
            symmetric,
            subject_kind,
            target_kind
        ],
    )?;
    result(w, &id)
}

pub(crate) fn timestamp(value: Option<&str>) -> Result<Option<String>> {
    value
        .map(|value| {
            if value.as_bytes().get(19) == Some(&b'.')
                && value.as_bytes()[20..]
                    .iter()
                    .skip(9)
                    .take_while(|b| b.is_ascii_digit())
                    .any(|&b| b != b'0')
            {
                return Err(invalid(
                    "relation validity timestamp exceeds nanosecond precision",
                ));
            }
            let utc = OffsetDateTime::parse(value, &Rfc3339)
                .map_err(|_| invalid("relation validity requires an RFC3339 timestamp"))?
                .checked_to_offset(UtcOffset::UTC)
                .ok_or_else(|| invalid("relation validity timestamp is out of range in UTC"))?;
            if !(0..=9999).contains(&utc.year()) {
                return Err(invalid(
                    "relation validity timestamp is out of RFC3339 range in UTC",
                ));
            }
            // Fixed-width fractional seconds make TEXT order match instant order.
            Ok(format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:09}Z",
                utc.year(),
                u8::from(utc.month()),
                utc.day(),
                utc.hour(),
                utc.minute(),
                utc.second(),
                utc.nanosecond()
            ))
        })
        .transpose()
}

fn endpoint_kind(db: &Connection, id: &str) -> Result<String> {
    let kind: String = db
        .query_row(
            "SELECT CASE WHEN p.id IS NOT NULL THEN 'predicate'
                              WHEN r.id IS NOT NULL THEN 'relation' ELSE o.kind END
                  FROM objects o LEFT JOIN predicates p ON p.id=o.id AND o.kind='concept'
                  LEFT JOIN relations r ON r.id=o.id AND o.kind='concept'
                  WHERE o.id=?1 AND o.trash_sequence IS NULL",
            [id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| Error::NotFound("relation endpoint does not exist".into()))?;
    if matches!(kind.as_str(), "predicate" | "relation") {
        return Err(invalid("internal objects cannot be relation endpoints"));
    }
    Ok(kind)
}

fn would_cycle(db: &Connection, subject: &str, predicate: &str, target: &str) -> Result<bool> {
    if !matches!(predicate, "part_of" | "supersedes") {
        return Ok(false);
    }
    Ok(db.query_row(
        "WITH RECURSIVE reached(id) AS (
        SELECT ?3 UNION SELECT t.live_id FROM relations r JOIN canonical s ON s.id=r.subject
        JOIN canonical t ON t.id=r.target JOIN reached ON s.live_id=reached.id
        JOIN objects o ON o.id=r.id AND o.kind='concept'
        WHERE r.predicate=?2 AND r.retired_sequence IS NULL
    ) SELECT EXISTS(SELECT 1 FROM reached WHERE id=?1)",
        params![subject, predicate, target],
        |row| row.get(0),
    )?)
}

fn evidence_rows(db: &Connection, id: &str) -> Result<Vec<Value>> {
    let mut stmt = db.prepare(
        "SELECT revision_id,stance,excerpt_id FROM evidence
                               WHERE relation_id=?1 ORDER BY revision_id,stance",
    )?;
    Ok(stmt
        .query_map([id], |row| {
            Ok(
                json!({"revision_id":row.get::<_,String>(0)?,"stance":row.get::<_,String>(1)?,
            "excerpt_id":row.get::<_,Option<String>>(2)?}),
            )
        })?
        .collect::<rusqlite::Result<_>>()?)
}

fn snapshot(db: &Connection, id: &str) -> Result<Value> {
    let (mut metadata, qualifiers) = db.query_row("SELECT subject,predicate,target,qualifiers,valid_from,valid_to,
        origin_actor,review_state,reviewer,recorded_sequence,retired_sequence FROM relations WHERE id=?1", [id], |r| {
        Ok((json!({"subject":r.get::<_,String>(0)?,"predicate":r.get::<_,String>(1)?,"target":r.get::<_,String>(2)?,
            "valid_from":r.get::<_,Option<String>>(4)?,"valid_to":r.get::<_,Option<String>>(5)?,
            "origin_actor":r.get::<_,String>(6)?,"review_state":r.get::<_,String>(7)?,"reviewer":r.get::<_,Option<String>>(8)?,
            "recorded_sequence":r.get::<_,i64>(9)?,"retired_sequence":r.get::<_,Option<i64>>(10)?}), r.get::<_,String>(3)?))
    })?;
    if !qualifiers.is_empty() {
        metadata["qualifiers"] = serde_json::from_str(&qualifiers)?;
    }
    metadata["evidence"] = json!(evidence_rows(db, id)?);
    Ok(metadata)
}

fn validate_evidence<'a>(
    db: &Connection,
    evidence: &'a [Evidence],
) -> Result<BTreeMap<(&'a str, &'static str), Option<&'a str>>> {
    let mut validated = BTreeMap::new();
    for item in evidence {
        let revision = item.revision_id.as_str();
        let internal: bool = db
            .query_row(
                "SELECT o.kind='concept' AND
                        (EXISTS(SELECT 1 FROM predicates p WHERE p.id=o.id) OR
                         EXISTS(SELECT 1 FROM relations r WHERE r.id=o.id))
                 FROM revisions v JOIN objects o ON o.id=v.object_id WHERE v.id=?1",
                [revision],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| Error::NotFound("evidence revision does not exist".into()))?;
        if internal {
            return Err(invalid("internal objects cannot be relation evidence"));
        }
        let excerpt = item.excerpt_id.as_deref();
        if let Some(excerpt) = excerpt
            && !db.query_row(
                "SELECT EXISTS(SELECT 1 FROM anchors WHERE id=?1 AND target_revision=?2)",
                params![excerpt, revision],
                |r| r.get::<_, bool>(0),
            )?
        {
            return Err(invalid(
                "evidence excerpt must anchor the evidence revision",
            ));
        }
        let entry = validated
            .entry((revision, item.stance.name()))
            .or_insert(None);
        if let Some(excerpt) = excerpt {
            if entry.is_some_and(|prior| prior != excerpt) {
                return Err(conflict("conflicting evidence excerpts"));
            }
            *entry = Some(excerpt);
        }
    }
    Ok(validated)
}

pub(crate) fn relate(w: &Write<'_>, input: Value) -> Result<Value> {
    assert_relation(w, serde_json::from_value(input)?, false)
}

fn assert_relation(w: &Write<'_>, mut input: Relate, replacement: bool) -> Result<Value> {
    let review = match (w.human, input.review_state) {
        (true, state) => state.unwrap_or(Review::Accepted),
        (false, Some(Review::Proposed)) => Review::Proposed,
        (false, _) => return Err(invalid("non-human assertions must be explicitly proposed")),
    }
    .name();
    for endpoint in [&mut input.subject, &mut input.target] {
        if let Some(live) =
            w.db.query_row(
                "SELECT survivor FROM merges WHERE loser=? AND undone IS NULL",
                [&*endpoint],
                |r| r.get::<_, String>(0),
            )
            .optional()?
        {
            *endpoint = live;
        }
    }
    if input.subject == input.target {
        return Err(invalid("self-links are not allowed"));
    }
    let (symmetric, subject_kind, target_kind): (bool, Option<String>, Option<String>) =
        w.db.query_row(
            "SELECT symmetric,subject_kind,target_kind FROM predicates WHERE key=?1",
            [&input.predicate],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| Error::NotFound("predicate does not exist".into()))?;
    let subject = endpoint_kind(w.db, &input.subject)?;
    let target = endpoint_kind(w.db, &input.target)?;
    let matches = |s: &str, t: &str| {
        subject_kind.as_deref().is_none_or(|k| k == s)
            && target_kind.as_deref().is_none_or(|k| k == t)
    };
    if !(matches(&subject, &target) || symmetric && matches(&target, &subject)) {
        return Err(invalid("relation endpoints do not satisfy predicate kinds"));
    }
    if symmetric && input.subject > input.target {
        std::mem::swap(&mut input.subject, &mut input.target);
    }
    let from = timestamp(input.valid_from.as_deref())?;
    let to = timestamp(input.valid_to.as_deref())?;
    if from
        .as_ref()
        .zip(to.as_ref())
        .is_some_and(|(from, to)| from >= to)
    {
        return Err(invalid("relation validity end must follow start"));
    }
    let qualifiers = if let Some(value) = &mut input.qualifiers {
        value.sort_all_objects();
        serde_json::to_string(value)?
    } else {
        String::new()
    };
    let evidence = validate_evidence(w.db, &input.evidence)?;
    let existing: Option<(String, String)> = w.db.query_row("SELECT r.id,r.review_state FROM relations r
        JOIN objects o ON o.id=r.id AND o.kind='concept'
        WHERE r.subject=?1 AND r.predicate=?2 AND r.target=?3 AND r.qualifiers=?4 AND r.valid_from IS ?5 AND r.valid_to IS ?6
        AND r.retired_sequence IS NULL", params![input.subject,input.predicate,input.target,qualifiers,from,to],
        |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    let (id, review) = if let Some((id, state)) = existing {
        if replacement {
            return Err(conflict("correction would duplicate an active relation"));
        }
        let mut changed = false;
        for ((revision, stance), excerpt) in evidence {
            let old: Option<Option<String>> = w.db.query_row(
                "SELECT excerpt_id FROM evidence WHERE relation_id=?1 AND revision_id=?2 AND stance=?3",
                params![id,revision,stance], |r| r.get(0)).optional()?;
            match old {
                Some(Some(prior)) if excerpt.is_some_and(|next| next != prior.as_str()) => {
                    return Err(conflict("conflicting evidence excerpts"));
                }
                Some(Some(_)) => continue,
                Some(None) if excerpt.is_none() => continue,
                _ => {}
            }
            if !w.human && state == "accepted" {
                return Err(conflict(
                    "only humans can add evidence to accepted assertions",
                ));
            }
            w.db.execute("INSERT INTO evidence(relation_id,revision_id,stance,excerpt_id) VALUES(?1,?2,?3,?4)
                          ON CONFLICT(relation_id,revision_id,stance) DO UPDATE SET excerpt_id=excluded.excerpt_id",
                          params![id,revision,stance,excerpt])?;
            changed = true;
        }
        if changed {
            w.revise(&id, w.version(&id)?, None, None, &snapshot(w.db, &id)?)?;
        }
        (id, state)
    } else {
        if would_cycle(w.db, &input.subject, &input.predicate, &input.target)? {
            return Err(conflict("relation would create a hierarchy cycle"));
        }
        let id = w.create("relation", None, None, &json!({}), false)?;
        w.db.execute("INSERT INTO relations(id,subject,predicate,target,qualifiers,valid_from,valid_to,origin_actor,
            review_state,recorded_sequence) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![id,input.subject,input.predicate,input.target,qualifiers,from,to,w.actor,review,w.seq])?;
        for ((revision, stance), excerpt) in evidence {
            w.db.execute("INSERT INTO evidence(relation_id,revision_id,stance,excerpt_id) VALUES(?1,?2,?3,?4)",
                params![id,revision,stance,excerpt])?;
        }
        w.db.execute(
            "UPDATE revisions SET metadata=?1 WHERE id=?2",
            params![snapshot(w.db, &id)?.to_string(), w.revision(&id)?],
        )?;
        (id, review.to_owned())
    };
    let mut response = result(w, &id)?;
    response["review_state"] = json!(review);
    Ok(response)
}

pub(crate) fn update(w: &Write<'_>, input: Value) -> Result<Value> {
    let (id, expected, accept, replacement) = match serde_json::from_value(input)? {
        Update::Accept {
            id,
            expected_version,
        } => (id, expected_version, true, None),
        Update::Retire {
            id,
            expected_version,
        } => (id, expected_version, false, None),
        Update::Correct {
            id,
            expected_version,
            replacement,
        } => (id, expected_version, false, Some(replacement)),
    };
    if !w.human {
        return Err(invalid(
            "relation review and correction require a human actor",
        ));
    }
    w.require(&id, expected)?;
    let (state, retired): (String, Option<i64>) =
        w.db.query_row(
            "SELECT r.review_state,r.retired_sequence FROM relations r
             JOIN objects o ON o.id=r.id AND o.kind='concept' WHERE r.id=?1",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| Error::NotFound("relation does not exist".into()))?;
    if retired.is_some() {
        return Err(conflict("relation is already retired"));
    }
    if accept {
        if state != "proposed" {
            return Err(conflict("only proposed relations can be accepted"));
        }
        w.db.execute(
            "UPDATE relations SET review_state='accepted',reviewer=?2 WHERE id=?1",
            params![id, w.actor],
        )?;
    } else {
        w.db.execute(
            "UPDATE relations SET retired_sequence=?2 WHERE id=?1",
            params![id, w.seq],
        )?;
    }
    let mut metadata = snapshot(w.db, &id)?;
    if let Some(replacement) = replacement {
        let mut response = assert_relation(w, replacement, true)?;
        metadata["replacement_id"] = response["id"].clone();
        w.revise(&id, expected, None, None, &metadata)?;
        response["retired_id"] = json!(id);
        return Ok(response);
    }
    w.revise(&id, expected, None, None, &metadata)?;
    let mut response = result(w, &id)?;
    response["review_state"] = metadata["review_state"].clone();
    Ok(response)
}
