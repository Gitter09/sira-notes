use crate::{Library, Result, query};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Read capabilities shared by the desktop library and the offline phone projection.
#[derive(Debug, Deserialize, Serialize)]
#[serde(
    tag = "operation",
    content = "arguments",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum ClientQuery {
    Status,
    Read(Value),
    History(Value),
    Search(Value),
    Resolve(Value),
    Connections(Value),
}
#[derive(Debug, Serialize)]
pub struct ClientReply {
    pub api_version: u8,
    pub library_id: String,
    pub sequence: i64,
    pub result: Value,
}
impl ClientQuery {
    pub(crate) fn execute(self, conn: &Connection) -> Result<ClientReply> {
        let tx = conn.unchecked_transaction()?;
        let (library_id, sequence) = tx.query_row("SELECT id,seq FROM library", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
        let result = match self {
            Self::Status => json!({}),
            Self::Read(v) => query::query(&tx, "read", v)?,
            Self::History(v) => query::query(&tx, "history", v)?,
            Self::Search(v) => query::query(&tx, "search", v)?,
            Self::Resolve(v) => query::query(&tx, "resolve", v)?,
            Self::Connections(v) => query::query(&tx, "connections", v)?,
        };
        tx.commit()?;
        Ok(ClientReply {
            api_version: 1,
            library_id,
            sequence,
            result,
        })
    }
}
impl Library {
    pub fn query(&self, request: ClientQuery) -> Result<ClientReply> {
        request.execute(&self.conn)
    }
}
