use super::{LibraryMirror, Result};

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
    ) -> Result<ShelfPage> {
        let page = self
            .lock()?
            .shelf(&text, kind.as_deref(), cursor.as_deref())?;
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
