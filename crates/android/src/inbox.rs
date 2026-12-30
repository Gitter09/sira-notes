use kernel::Library;

use crate::Result;

#[derive(uniffi::Record)]
pub struct InboxItem {
    pub id: String,
    pub title: String,
    pub text: String,
    pub extracted: String,
    pub passage: Option<String>,
    pub kind: String,
    pub created: String,
}

#[derive(uniffi::Record)]
pub struct InboxMedia {
    pub media_type: String,
    pub path: String,
}

#[uniffi::export]
pub fn inbox_media(root: String, id: String) -> Result<Vec<InboxMedia>> {
    Ok(Library::open(root)?
        .inbox_media(&id)?
        .into_iter()
        .map(|(media_type, path)| InboxMedia { media_type, path })
        .collect())
}

#[uniffi::export]
pub fn inbox_page(root: String, archived: bool, offset: u32) -> Result<Vec<InboxItem>> {
    Ok(Library::open(root)?
        .inbox_page(archived, offset)?
        .into_iter()
        .map(|item| InboxItem {
            id: item.id,
            title: item.title,
            text: item.text,
            extracted: item.extracted,
            passage: item.passage,
            kind: item.kind,
            created: item.created,
        })
        .collect())
}

#[uniffi::export]
pub fn inbox_archive(root: String, id: String, archived: bool) -> Result<()> {
    Ok(Library::open(root)?.inbox_archive(&id, archived)?)
}

#[uniffi::export]
pub fn inbox_process(
    root: String,
    id: String,
    text: String,
    title: String,
    note_id: Option<String>,
    source_id: Option<String>,
) -> Result<String> {
    Ok(Library::open(root)?.inbox_process(
        &id,
        &text,
        &title,
        note_id.as_deref(),
        source_id.as_deref(),
    )?)
}
