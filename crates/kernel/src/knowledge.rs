use crate::{Error, Library, Result, anchor, conversation, document, query, relation};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub(crate) fn invalid(message: &str) -> Error {
    Error::Invalid(message.into())
}

pub(crate) fn field<'a>(input: &'a Value, key: &str) -> Result<&'a str> {
    nonblank(input.get(key), key)
}

fn nonblank<'a>(value: Option<&'a Value>, key: &str) -> Result<&'a str> {
    value
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| invalid(&format!("{key} must be a nonblank string")))
}

pub(crate) fn uid() -> String {
    Uuid::now_v7().to_string()
}

pub(crate) fn index_search(db: &Connection, id: Option<&str>) -> Result<()> {
    project_search(db, id, false)
}

pub(crate) fn index_mirror_changes(db: &Connection) -> Result<()> {
    db.execute(
        "DELETE FROM search_fts WHERE object_id IN search_changes",
        [],
    )?;
    project_search(db, None, true)?;
    db.execute("DELETE FROM search_changes", [])?;
    Ok(())
}

fn project_search(db: &Connection, id: Option<&str>, changed_only: bool) -> Result<()> {
    // Aggregate once per projection: live_aliases includes merged titles and its
    // UNION would otherwise rescan the object table for every indexed row.
    macro_rules! projection {
        ($filter:literal, $aliases:literal, $rowid:literal) => {
            concat!(
                "INSERT INTO search_fts(rowid,object_id,title,body,aliases)
                 SELECT ", $rowid, ", o.id,
                        CASE WHEN c.id IS NOT NULL THEN json_extract(c.metadata,'$.reading_context.title')
                             ELSE r.title END,
                        CASE WHEN c.id IS NOT NULL THEN concat_ws(' ',json_extract(c.metadata,'$.comment'),
                                                                     json_extract(c.metadata,'$.selector.quote'))
                             ELSE r.content END,
                        a.spellings
                 FROM objects o
                 LEFT JOIN (SELECT object_id, group_concat(spelling,' ' ORDER BY spelling) AS spellings
                            FROM live_aliases ", $aliases, " GROUP BY object_id) a ON a.object_id=o.id
                 LEFT JOIN captures c ON c.id=o.id AND o.kind='capture'
                 LEFT JOIN revisions r ON r.id=o.current_revision AND o.kind<>'capture'
                 WHERE o.trash_sequence IS NULL
                   AND NOT EXISTS(SELECT 1 FROM merges WHERE loser=o.id AND undone IS NULL)
                   AND NOT EXISTS(SELECT 1 FROM hidden_objects WHERE id=o.id)
                   AND (c.id IS NOT NULL OR r.title IS NOT NULL OR r.content IS NOT NULL)
                   AND (o.kind<>'concept' OR (
                       NOT EXISTS(SELECT 1 FROM relations e WHERE e.id=o.id)
                       AND NOT EXISTS(SELECT 1 FROM predicates p WHERE p.id=o.id)))",
                $filter
            )
        };
    }
    match id {
        Some(id) => db
            .prepare_cached(projection!(" AND o.id=?1", "WHERE object_id=?1", "NULL"))?
            .execute([id])?,
        None if changed_only => db.execute(
            projection!(
                " AND o.id IN search_changes",
                "WHERE object_id IN search_changes",
                "o.rowid"
            ),
            [],
        )?,
        None => db.execute(projection!("", "", "NULL"), [])?,
    };
    Ok(())
}

pub(crate) struct Write<'a> {
    pub(crate) db: &'a Connection,
    pub(crate) seq: i64,
    pub(crate) actor: &'a str,
    pub(crate) human: bool,
}

impl Write<'_> {
    pub(crate) fn create(
        &self,
        kind: &str,
        title: Option<&str>,
        content: Option<&str>,
        metadata: &Value,
        inbox: bool,
    ) -> Result<String> {
        let (stored_kind, searchable) = match kind {
            "relation" | "predicate" => ("concept", false),
            "note" | "block" | "concept" | "source" | "excerpt" | "conversation" | "message"
            | "diagram" | "collection" | "board" => (kind, true),
            _ => return Err(invalid("unsupported object kind")),
        };
        let id = uid();
        let revision = uid();
        self.db.execute(
            "INSERT INTO objects(id, kind, current_revision, version, created_sequence, inbox)
             VALUES (?1, ?2, ?3, 1, ?4, ?5)",
            params![id, stored_kind, revision, self.seq, inbox],
        )?;
        self.insert_revision(&id, &revision, 1, title, content, metadata)?;
        self.change_item(&id, None, 1)?;
        if searchable {
            index_search(self.db, Some(&id))?;
        }
        Ok(id)
    }

    pub(crate) fn revise(
        &self,
        id: &str,
        expected: i64,
        title: Option<&str>,
        content: Option<&str>,
        metadata: &Value,
    ) -> Result<i64> {
        self.require(id, expected)?;
        let version = expected
            .checked_add(1)
            .ok_or_else(|| Error::Corrupt("object version overflow".into()))?;
        let revision = uid();
        self.insert_revision(id, &revision, version, title, content, metadata)?;
        self.db.execute(
            "UPDATE objects SET current_revision = ?2, version = ?3 WHERE id = ?1",
            params![id, revision, version],
        )?;
        self.change_item(id, Some(expected), version)?;
        self.db
            .execute("DELETE FROM search_fts WHERE object_id = ?1", [id])?;
        index_search(self.db, Some(id))?;
        Ok(version)
    }

    pub(crate) fn revision(&self, id: &str) -> Result<String> {
        self.current(
            "SELECT current_revision FROM objects WHERE id = ?1 AND trash_sequence IS NULL",
            id,
        )
    }

    pub(crate) fn version(&self, id: &str) -> Result<i64> {
        self.current(
            "SELECT version FROM objects WHERE id = ?1 AND trash_sequence IS NULL
             AND NOT EXISTS(SELECT 1 FROM merges WHERE loser=?1 AND undone IS NULL)",
            id,
        )
    }

    pub(crate) fn require(&self, id: &str, expected: i64) -> Result<()> {
        let current = self.version(id)?;
        if expected != current {
            return Err(Error::Conflict(format!("object version is {current}")));
        }
        Ok(())
    }

    fn current<T: rusqlite::types::FromSql>(&self, sql: &str, id: &str) -> Result<T> {
        self.db
            .query_row(sql, [id], |row| row.get(0))
            .optional()?
            .ok_or_else(|| Error::NotFound("object not found".into()))
    }

    fn insert_revision(
        &self,
        id: &str,
        revision: &str,
        version: i64,
        title: Option<&str>,
        content: Option<&str>,
        metadata: &Value,
    ) -> Result<()> {
        self.db.execute(
            "INSERT INTO revisions(id, object_id, version, seq, author, title, format, content, metadata)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'text', ?7, ?8)",
            params![revision, id, version, self.seq, self.actor, title, content, metadata.to_string()],
        )?;
        Ok(())
    }

    fn change_item(&self, id: &str, old: Option<i64>, new: i64) -> Result<()> {
        self.db.execute(
            "INSERT INTO change_items(seq, object_id, old_version, new_version)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(seq, object_id) DO UPDATE SET new_version = excluded.new_version",
            params![self.seq, id, old, new],
        )?;
        Ok(())
    }
}

impl Library {
    pub fn reindex(&mut self) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        crate::interchange::reindex(&tx)?;
        tx.commit()?;
        Ok(())
    }

    /// Execute one knowledge operation. Mutations and their replay receipts commit together.
    pub fn operate(&mut self, op: &str, mut input: Value) -> Result<Value> {
        let fields = input
            .as_object_mut()
            .ok_or_else(|| invalid("expected JSON object"))?;
        if let Some(version) = fields.remove("api_version") {
            match version.as_u64() {
                Some(1) => {}
                Some(_) => return Err(Error::Unsupported("operation API version".into())),
                None => return Err(invalid("api_version must be an unsigned integer")),
            }
        }
        match op {
            "read" | "search" | "resolve" | "connections" | "history" => {
                let tx = self.conn.transaction()?;
                let result = query::query(&tx, op, input)?;
                tx.commit()?;
                return Ok(result);
            }
            "create" | "update" | "capture" | "relate" | "inbox_process" => {}
            _ => return Err(invalid("unknown operation")),
        }
        let client_id = fields.remove("client_id");
        let client = nonblank(client_id.as_ref(), "client_id")?;
        let request_id = fields.remove("request_id");
        let request = nonblank(request_id.as_ref(), "request_id")?;
        let actor_kind = fields.remove("actor_kind");
        let kind = match actor_kind.as_ref().map(Value::as_str) {
            None | Some(Some("human")) => "human",
            Some(Some("integration")) => "integration",
            Some(Some("model")) => "model",
            _ => return Err(invalid("actor_kind must be human, integration, or model")),
        };
        let digest = hex::encode(Sha256::digest(serde_json_canonicalizer::to_vec(&(
            op, &input,
        ))?));
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch("PRAGMA defer_foreign_keys = ON")?;
        if let Some((previous_kind, previous, result)) = tx
            .query_row(
                "SELECT k.kind, r.payload_digest, o.result_json
                 FROM knowledge_clients k
                 JOIN requests r ON r.client_id = k.actor
                 LEFT JOIN operation_results o ON o.client_id = r.client_id
                     AND o.request_id = r.request_id
                 WHERE k.client_id = ?1 AND r.request_id = ?2
                 ORDER BY k.kind = ?3 LIMIT 1",
                params![client, request, kind],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                    ))
                },
            )
            .optional()?
        {
            if previous_kind != kind {
                return Err(Error::Conflict(
                    "request ID already used with a different actor kind".into(),
                ));
            }
            if previous != digest {
                return Err(Error::Conflict(
                    "request ID already used with a different payload".into(),
                ));
            }
            let result =
                result.ok_or_else(|| Error::Corrupt("missing operation replay result".into()))?;
            return serde_json::from_str(&result)
                .map_err(|_| Error::Corrupt("invalid operation replay result".into()));
        }

        let actor = scoped_actor(&tx, client, kind)?;
        let seq = tx.query_row(
            "UPDATE library SET seq = seq + 1 RETURNING seq",
            [],
            |row| row.get(0),
        )?;
        let write = Write {
            db: &tx,
            seq,
            actor: &actor,
            human: kind == "human",
        };
        let handler = mutation(op, &input)?;
        // Only this handler branch changes document revisions without changing
        // structure or visibility. Older, undifferentiated updates stay conservative.
        let change = if op == "update" && input["action"] == "edit" {
            "edit"
        } else {
            op
        };
        let result = handler(&write, input)?;
        let id = result
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::Corrupt("mutation did not return its object ID".into()))?;
        let version: i64 = tx.query_row("SELECT version FROM objects WHERE id=?1", [id], |r| {
            r.get(0)
        })?;
        if op == "capture" {
            tx.execute(
                "UPDATE objects SET inbox = 1 WHERE id = ?1 AND created_sequence = ?2",
                params![id, seq],
            )?;
        }
        // Reusing an object still commits a receipt and an audit row with a stable revision FK.
        tx.execute(
            "INSERT INTO change_items(seq, object_id, old_version, new_version)
             VALUES (?1, ?2, ?3, ?3) ON CONFLICT(seq, object_id) DO NOTHING",
            params![seq, id, version],
        )?;
        tx.execute(
            "INSERT INTO changes(seq, actor, recorded_at, operation, object_id, old_version, new_version)
             SELECT seq, ?3, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), ?4, object_id, old_version, new_version
             FROM change_items WHERE seq = ?1 AND object_id = ?2",
            params![seq, id, actor, change],
        )?;
        tx.execute(
            "INSERT INTO requests(client_id, request_id, payload_digest, result_id, result_version)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![actor, request, digest, id, version],
        )?;
        tx.execute(
            "INSERT INTO operation_results(client_id, request_id, result_json) VALUES (?1, ?2, ?3)",
            params![actor, request, result.to_string()],
        )?;
        tx.commit()?;
        Ok(result)
    }
}

fn scoped_actor(db: &Connection, client: &str, kind: &str) -> Result<String> {
    if let Some(actor) = db
        .query_row(
            "SELECT actor FROM knowledge_clients WHERE client_id = ?1 AND kind = ?2",
            [client, kind],
            |row| row.get(0),
        )
        .optional()?
    {
        return Ok(actor);
    }
    let actor = uid();
    db.execute(
        "INSERT INTO actors(id, kind, display_label) VALUES (?1, ?2, ?3)",
        params![actor, kind, client],
    )?;
    db.execute(
        "INSERT INTO knowledge_clients(client_id, kind, actor) VALUES (?1, ?2, ?3)",
        params![client, kind, actor],
    )?;
    Ok(actor)
}

type Mutation = fn(&Write<'_>, Value) -> Result<Value>;

fn mutation(op: &str, input: &Value) -> Result<Mutation> {
    match op {
        "create" => match field(input, "kind")? {
            "note" | "block" | "concept" => Ok(document::create),
            "source" | "excerpt" => Ok(anchor::create),
            "predicate" => Ok(relation::create),
            "board" => Ok(crate::views::create),
            "collection" => Ok(crate::views::create_collection),
            _ => Err(invalid("unknown create kind")),
        },
        "capture" => match field(input, "kind")? {
            "note" => Ok(document::create),
            "source" | "excerpt" | "promote" => Ok(anchor::create),
            "conversation" => Ok(conversation::capture),
            _ => Err(invalid("unknown capture kind")),
        },
        "update" => match field(input, "action")? {
            "edit" | "move" | "split" => Ok(document::update),
            "revise_source" => Ok(anchor::update),
            "board" => Ok(crate::views::update),
            "collection" => Ok(crate::views::update_collection),
            "accept" | "retire" | "correct" => Ok(relation::update),
            "alias" | "define_property" | "set_membership" | "set_type" | "set_property"
            | "merge" | "undo_merge" | "trash" | "restore" => Ok(crate::identity::update),
            _ => Err(invalid("unknown update action")),
        },
        "relate" => Ok(relation::relate),
        "inbox_process" => Ok(crate::inbox::process),
        _ => Err(invalid("unknown mutation")),
    }
}
