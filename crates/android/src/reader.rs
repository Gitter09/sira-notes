use super::{LibraryMirror, Result};

#[derive(uniffi::Record)]
pub struct ReadingConnections {
    pub rows: Vec<ReadingConnection>,
    pub next: Option<String>,
    pub truncated: bool,
}

#[derive(uniffi::Enum)]
pub enum ReadingConnectionKind {
    Evidence,
    Backlink,
    Exchange,
    Related,
}

#[derive(uniffi::Record)]
pub struct ReadingConnection {
    pub id: String,
    pub revision: Option<String>,
    pub title: String,
    pub detail: String,
    pub kind: ReadingConnectionKind,
}

#[uniffi::export]
impl LibraryMirror {
    pub fn reading_connections(
        &self,
        id: String,
        cursor: Option<String>,
    ) -> Result<ReadingConnections> {
        if id.trim().is_empty() || id.len() > 128 {
            return Err(super::BridgeError::Invalid {
                detail: "invalid reader identifier".into(),
            });
        }
        let mut arguments = serde_json::json!({ "id": id, "limit": 16 });
        if let Some(cursor) = cursor {
            arguments["cursor"] = cursor.into();
        }
        let mirror = self.lock()?;
        let result = mirror
            .query(kernel::ClientQuery::Connections(arguments))?
            .result;
        let array = |name: &str| {
            result[name]
                .as_array()
                .ok_or_else(|| super::BridgeError::Corrupt {
                    detail: "invalid connections reply".into(),
                })
        };
        let objects: std::collections::HashMap<_, _> = array("objects")?
            .iter()
            .filter_map(|object| Some((object["id"].as_str()?, object)))
            .collect();
        let mut rows = Vec::new();
        let mut omitted = false;
        for edge in array("items")? {
            let Some(other) = edge["other_id"].as_str() else {
                continue;
            };
            let Some(object) = objects.get(other) else {
                continue;
            };
            let inverse = edge["inverse"].as_bool().unwrap_or_default();
            let predicate = edge["predicate"].as_str().unwrap_or_default();
            let kind = object["kind"].as_str().unwrap_or_default();
            if !(inverse && predicate == "part_of") {
                let revision = if inverse {
                    None
                } else if predicate == "anchor" {
                    edge["revision_id"].as_str()
                } else {
                    edge["pinned_revision"].as_str()
                };
                let target = if revision.is_some() {
                    edge["target"].as_str().unwrap_or(other)
                } else {
                    other
                };
                let group = match kind {
                    "source" | "excerpt" => ReadingConnectionKind::Evidence,
                    "conversation" | "message" => ReadingConnectionKind::Exchange,
                    _ if predicate == "anchor" => ReadingConnectionKind::Evidence,
                    _ if inverse => ReadingConnectionKind::Backlink,
                    _ => ReadingConnectionKind::Related,
                };
                rows.push(ReadingConnection {
                    id: target.into(),
                    revision: revision.map(str::to_owned),
                    title: connection_title(object),
                    detail: edge["label"].as_str().unwrap_or_default().into(),
                    kind: group,
                });
            }
            if let Some(evidence) = edge["evidence"].as_array() {
                omitted |= edge["evidence_truncated"].as_bool().unwrap_or_default();
                for entry in evidence {
                    let excerpt = &entry["excerpt"];
                    let (target, revision, title) = if excerpt.is_object() {
                        (
                            excerpt["id"].as_str(),
                            excerpt["revision_id"].as_str(),
                            connection_title(excerpt),
                        )
                    } else {
                        (
                            entry["object_id"].as_str(),
                            entry["revision_id"].as_str(),
                            "Evidence revision".into(),
                        )
                    };
                    if let (Some(target), Some(revision)) = (target, revision) {
                        rows.push(ReadingConnection {
                            id: target.into(),
                            revision: Some(revision.into()),
                            title,
                            detail: entry["stance"].as_str().unwrap_or_default().into(),
                            kind: ReadingConnectionKind::Evidence,
                        });
                    }
                }
            }
        }
        Ok(ReadingConnections {
            rows,
            next: result["next_cursor"].as_str().map(str::to_owned),
            truncated: omitted || !result["reason"].is_null(),
        })
    }
}

fn connection_title(object: &serde_json::Value) -> String {
    object["title"]
        .as_str()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| match object["kind"].as_str() {
            Some("conversation" | "message") => "Saved exchange",
            Some("excerpt") => "Excerpt",
            Some("source") => "Source",
            _ => "Untitled",
        })
        .into()
}

#[derive(uniffi::Record)]
pub struct ShelfPage {
    pub rows: Vec<ShelfRow>,
    pub next: Option<String>,
    pub refreshed_at: Option<i64>,
    pub restarted: bool,
}

#[derive(uniffi::Record)]
pub struct ShelfRow {
    pub id: String,
    pub revision: String,
    pub kind: String,
    pub title: String,
    pub snippet: String,
    pub offset: u32,
}

#[derive(uniffi::Record)]
pub struct ReadingPage {
    pub title: String,
    pub revision: String,
    pub kind: String,
    pub passages: Vec<ReadingPassage>,
    pub focus: u32,
    pub previous: Option<u32>,
    pub next: Option<u32>,
}

#[derive(uniffi::Record)]
pub struct ReadingPassage {
    pub anchor: String,
    pub text: String,
    pub locator: String,
    pub digest: Option<String>,
}

#[uniffi::export]
impl LibraryMirror {
    pub fn shelf(
        &self,
        text: String,
        kind: Option<String>,
        cursor: Option<String>,
        collection_id: Option<String>,
    ) -> Result<ShelfPage> {
        let page = self.lock()?.collection_shelf(
            &text,
            kind.as_deref(),
            cursor.as_deref(),
            collection_id.as_deref(),
        )?;
        Ok(ShelfPage {
            rows: page
                .rows
                .into_iter()
                .map(|row| ShelfRow {
                    id: row.id,
                    revision: row.revision,
                    kind: row.kind,
                    title: row.title,
                    snippet: row.snippet,
                    offset: row.offset,
                })
                .collect(),
            next: page.next,
            refreshed_at: page.refreshed_at,
            restarted: page.restarted,
        })
    }

    pub fn read_page(
        &self,
        id: String,
        revision: Option<String>,
        offset: u32,
    ) -> Result<ReadingPage> {
        let page = self.lock()?.read_page(&id, revision.as_deref(), offset)?;
        Ok(ReadingPage {
            title: page.title,
            revision: page.revision,
            kind: page.kind,
            passages: page
                .passages
                .into_iter()
                .map(|passage| ReadingPassage {
                    anchor: passage.anchor,
                    text: passage.text,
                    locator: passage.locator,
                    digest: passage.digest,
                })
                .collect(),
            focus: page.focus,
            previous: page.previous,
            next: page.next,
        })
    }
}
