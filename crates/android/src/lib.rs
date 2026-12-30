use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

use kernel::{CaptureManifest, Library, Receipt};

uniffi::setup_scaffolding!();

mod reader;
pub use reader::{ReadingPage, ReadingPassage, ShelfPage, ShelfRow};

#[cfg(feature = "desktop")]
mod inbox;
#[cfg(feature = "desktop")]
mod receiving;

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum BridgeError {
    #[error("{detail}")]
    Invalid { detail: String },
    #[error("{detail}")]
    Conflict { detail: String },
    #[error("{detail}")]
    NotFound { detail: String },
    #[error("{detail}")]
    Corrupt { detail: String },
    #[error("{detail}")]
    Unsupported { detail: String },
    #[error("query or library changed; restart pagination")]
    StaleCursor,
    #[error("library is busy")]
    Busy,
    #[error("{detail}")]
    Storage { detail: String },
}

impl From<kernel::Error> for BridgeError {
    fn from(error: kernel::Error) -> Self {
        let detail = error.to_string();
        match error {
            kernel::Error::Invalid(_) | kernel::Error::Json(_) => Self::Invalid { detail },
            kernel::Error::Conflict(_) => Self::Conflict { detail },
            kernel::Error::StaleCursor => Self::StaleCursor,
            kernel::Error::NotFound(_) => Self::NotFound { detail },
            kernel::Error::Corrupt(_) => Self::Corrupt { detail },
            kernel::Error::Unsupported(_) => Self::Unsupported { detail },
            kernel::Error::Busy => Self::Busy,
            kernel::Error::Io(_) | kernel::Error::Sql(_) => Self::Storage { detail },
        }
    }
}

type Result<T, E = BridgeError> = std::result::Result<T, E>;

#[derive(uniffi::Enum)]
pub enum TransferStatus {
    Pending,
    Delivered,
    Attention,
}

#[derive(uniffi::Enum)]
pub enum HistoryFilter {
    All,
    Pending,
    Delivered,
    Processed,
    Archived,
}

#[derive(uniffi::Record)]
pub struct HistoryRow {
    pub manifest_json: String,
    pub delivery: TransferStatus,
    pub archived: Option<bool>,
    pub processed: bool,
    pub note_id: Option<String>,
    pub source_created: Option<String>,
    pub source_photo: bool,
}

#[derive(uniffi::Record)]
pub struct PendingPage {
    pub ids: Vec<String>,
    pub next: Option<i64>,
    pub through: i64,
}

#[derive(uniffi::Record)]
pub struct HistoryPage {
    pub rows: Vec<HistoryRow>,
    pub next: Option<i64>,
    pub refreshed_at: Option<i64>,
}

impl From<kernel::TransferStatus> for TransferStatus {
    fn from(value: kernel::TransferStatus) -> Self {
        match value {
            kernel::TransferStatus::Pending => Self::Pending,
            kernel::TransferStatus::Delivered => Self::Delivered,
            kernel::TransferStatus::Attention => Self::Attention,
        }
    }
}

#[cfg(feature = "desktop")]
#[derive(uniffi::Enum)]
pub enum DesktopCommand {
    Create,
    Update,
    Capture,
    Relate,
}

fn decode_query(request: &str) -> Result<kernel::ClientQuery> {
    Ok(serde_json::from_value(kernel::parse_input(request)?).map_err(kernel::Error::from)?)
}

#[derive(uniffi::Object)]
pub struct Store {
    library: Mutex<Library>,
    lexical_staging: PathBuf,
    canonical_staging: PathBuf,
}

#[uniffi::export]
impl Store {
    #[uniffi::constructor]
    pub fn open(path: String) -> Result<Arc<Self>> {
        let root = PathBuf::from(path);
        Self::wrap(Library::open(&root)?, root)
    }

    #[uniffi::constructor]
    pub fn init(path: String) -> Result<Arc<Self>> {
        let root = PathBuf::from(path);
        Self::wrap(Library::init(&root)?, root)
    }
}

#[cfg(feature = "desktop")]
#[uniffi::export]
impl Store {
    pub fn query(&self, request: String) -> Result<String> {
        let query = decode_query(&request)?;
        encode(&self.lock()?.query(query)?)
    }

    pub fn mutate(&self, command: DesktopCommand, request: String) -> Result<String> {
        let op = match command {
            DesktopCommand::Create => "create",
            DesktopCommand::Update => "update",
            DesktopCommand::Capture => "capture",
            DesktopCommand::Relate => "relate",
        };
        let input = kernel::parse_input(&request)?;
        encode(&self.lock()?.operate(op, input)?)
    }
}

#[uniffi::export]
impl Store {
    pub fn save_capture(
        &self,
        manifest_json: String,
        staged_files: Vec<String>,
        request_id: String,
    ) -> Result<String> {
        let manifest = CaptureManifest::parse(&manifest_json)?;
        let staged = staged_files
            .iter()
            .map(|path| {
                let path = Path::new(path);
                let relative = path
                    .strip_prefix(&self.lexical_staging)
                    .or_else(|_| path.strip_prefix(&self.canonical_staging))
                    .ok()
                    .filter(|path| !path.as_os_str().is_empty())
                    .ok_or_else(|| BridgeError::Invalid {
                        detail: "asset path must be inside private staging".into(),
                    })?;
                Ok(self.canonical_staging.join(relative))
            })
            .collect::<Result<Vec<_>>>()?;
        encode(
            &self
                .lock()?
                .save_staged_capture(&manifest, &staged, &request_id)?,
        )
    }

    pub fn correct_capture(
        &self,
        expected_json: String,
        metadata_json: String,
        request_id: String,
    ) -> Result<String> {
        let expected = CaptureManifest::parse(&expected_json)?;
        let metadata = kernel::parse_input(&metadata_json)?;
        Ok(self
            .lock()?
            .correct_capture(&expected, &metadata, &request_id)?
            .id)
    }

    pub fn history_page(
        &self,
        destination: Option<String>,
        mirror: Option<Arc<LibraryMirror>>,
        filter: HistoryFilter,
        before: Option<i64>,
        capture_id: Option<String>,
    ) -> Result<HistoryPage> {
        let snapshot = mirror.as_ref().map(|m| m.lock()).transpose()?;
        let filter = match filter {
            HistoryFilter::All => kernel::HistoryFilter::All,
            HistoryFilter::Pending => kernel::HistoryFilter::Pending,
            HistoryFilter::Delivered => kernel::HistoryFilter::Delivered,
            HistoryFilter::Processed => kernel::HistoryFilter::Processed,
            HistoryFilter::Archived => kernel::HistoryFilter::Archived,
        };
        let page = self.lock()?.history_page(
            destination.as_deref(),
            snapshot.as_deref(),
            filter,
            before,
            capture_id.as_deref(),
        )?;
        Ok(HistoryPage {
            rows: page
                .rows
                .into_iter()
                .map(|row| {
                    Ok(HistoryRow {
                        manifest_json: encode(&row.manifest)?,
                        delivery: row.delivery.into(),
                        archived: row.archived,
                        processed: row.processed,
                        note_id: row.note_id,
                        source_created: row.source_created,
                        source_photo: row.source_photo,
                    })
                })
                .collect::<Result<_>>()?,
            next: page.next,
            refreshed_at: page.refreshed_at,
        })
    }

    pub fn recent_reading(&self, origin: String) -> Result<Option<String>> {
        Ok(self.lock()?.recent_reading(&origin)?)
    }

    pub fn list_inbox(&self) -> Result<String> {
        encode(&self.lock()?.list_inbox()?)
    }

    pub fn read_capture(&self, id: String) -> Result<String> {
        encode(&self.lock()?.read_capture(&id)?)
    }

    pub fn claim_transfer(&self, id: String, destination: String, manual: bool) -> Result<bool> {
        Ok(self.lock()?.claim_transfer(&id, &destination, manual)?)
    }

    pub fn finish_attempt(&self, id: String, reason: Option<String>) -> Result<()> {
        Ok(self.lock()?.finish_attempt(&id, reason)?)
    }

    pub fn transfer_state(&self, id: String) -> Result<String> {
        Ok(self.lock()?.transfer_state(&id)?)
    }

    pub fn transfer_statuses(
        &self,
        ids: Vec<String>,
        destination: Option<String>,
    ) -> Result<HashMap<String, TransferStatus>> {
        let statuses = self
            .lock()?
            .transfer_statuses(&ids, destination.as_deref())?;
        Ok(statuses
            .into_iter()
            .map(|(id, status)| (id, status.into()))
            .collect())
    }

    pub fn pending_transfers(&self, after: i64, through: Option<i64>) -> Result<PendingPage> {
        let page = self.lock()?.pending_transfers(after, through)?;
        Ok(PendingPage {
            ids: page.ids,
            next: page.next,
            through: page.through,
        })
    }

    pub fn record_receipt(&self, receipt_json: String) -> Result<()> {
        let receipt: Receipt = serde_json::from_str(&receipt_json).map_err(kernel::Error::from)?;
        Ok(self.lock()?.record_receipt(&receipt)?)
    }

    pub fn assign_destination(&self, id: String, destination: String) -> Result<()> {
        Ok(self.lock()?.assign_destination(&id, &destination)?)
    }
}

impl Store {
    fn wrap(library: Library, root: PathBuf) -> Result<Arc<Self>> {
        let root = std::path::absolute(root).map_err(kernel::Error::from)?;
        let canonical_root = root.canonicalize().map_err(kernel::Error::from)?;
        Ok(Arc::new(Self {
            library: Mutex::new(library),
            lexical_staging: root.join("staging"),
            canonical_staging: canonical_root.join("staging"),
        }))
    }

    fn lock(&self) -> Result<MutexGuard<'_, Library>> {
        self.library.lock().map_err(|_| BridgeError::Corrupt {
            detail: "library handle is poisoned".into(),
        })
    }
}

#[derive(uniffi::Enum)]
pub enum MirrorCommit {
    Updated,
    CleanupPending,
    PublicationUnconfirmed,
}

impl From<kernel::MirrorUpdate> for MirrorCommit {
    fn from(update: kernel::MirrorUpdate) -> Self {
        match update {
            kernel::MirrorUpdate::Updated => Self::Updated,
            kernel::MirrorUpdate::CleanupPending => Self::CleanupPending,
            kernel::MirrorUpdate::PublicationUnconfirmed => Self::PublicationUnconfirmed,
        }
    }
}

#[uniffi::export]
pub fn replacement_inventory(path: String, library_id: String) -> Result<Vec<u8>> {
    Ok(kernel::Mirror::replacement_inventory(
        Path::new(&path),
        &library_id,
    )?)
}

#[uniffi::export]
pub fn replace_mirror(path: String, library_id: String, delta: Vec<u8>) -> Result<MirrorCommit> {
    Ok(kernel::Mirror::replace(Path::new(&path), &library_id, &delta)?.into())
}

#[derive(uniffi::Object)]
pub struct LibraryMirror {
    inner: Mutex<kernel::Mirror>,
    stage: PathBuf,
}
impl LibraryMirror {
    fn lock(&self) -> Result<MutexGuard<'_, kernel::Mirror>> {
        self.inner.lock().map_err(|_| BridgeError::Corrupt {
            detail: "mirror handle is poisoned".into(),
        })
    }
}
#[uniffi::export]
impl LibraryMirror {
    #[uniffi::constructor]
    pub fn open(path: String, library_id: String) -> Result<Arc<Self>> {
        let root = PathBuf::from(path);
        let stage = root
            .parent()
            .ok_or_else(|| BridgeError::Invalid {
                detail: "expected private mirror path".into(),
            })?
            .to_owned();
        let inner = Mutex::new(kernel::Mirror::open(&root, &library_id)?);
        Ok(Arc::new(Self { inner, stage }))
    }
    pub fn checkpoint(&self) -> Result<Vec<u8>> {
        Ok(self.lock()?.checkpoint()?)
    }
    pub fn inventory(&self) -> Result<Vec<u8>> {
        Ok(self.lock()?.inventory()?)
    }
    pub fn apply_delta(&self, delta: Vec<u8>) -> Result<MirrorCommit> {
        Ok(self.lock()?.apply(&delta)?.into())
    }
    pub fn query(&self, request: String) -> Result<String> {
        let query = decode_query(&request)?;
        encode(&self.lock()?.query(query)?)
    }
    pub fn reading_titles(&self, ids: Vec<String>) -> Result<HashMap<String, String>> {
        Ok(self.lock()?.reading_titles(&ids)?)
    }
    pub fn cache_asset(&self, digest: String, path: String) -> Result<()> {
        let file = Path::new(&path);
        if file.parent() != Some(self.stage.as_path())
            || !file
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("asset-") && n.ends_with(".stage"))
        {
            return Err(BridgeError::Invalid {
                detail: "expected staged mirror attachment".into(),
            });
        }
        Ok(self.lock()?.cache_asset(&digest, file)?)
    }
    pub fn asset_path(&self, digest: String) -> Result<String> {
        Ok(self
            .lock()?
            .asset_path(&digest)?
            .to_string_lossy()
            .into_owned())
    }
}

fn encode(value: &impl serde::Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(|error| BridgeError::Corrupt {
        detail: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn mirror_reads_match_desktop_and_cannot_write() {
        let dir = tempfile::tempdir().unwrap();
        let mut mac = Library::init(dir.path().join("mac")).unwrap();
        mac.operate("create",serde_json::json!({"kind":"note","text":"cross platform","client_id":"test","request_id":"one"})).unwrap();
        let phone = LibraryMirror::open(
            dir.path().join("mirror").display().to_string(),
            mac.id().unwrap(),
        )
        .unwrap();
        phone
            .apply_delta(
                kernel::MirrorFeed::default()
                    .delta(&mac, &phone.checkpoint().unwrap())
                    .unwrap(),
            )
            .unwrap();
        let page = phone
            .shelf("cross platform".into(), Some("note".into()), None, None)
            .unwrap();
        let row = page.rows.into_iter().next().unwrap();
        let page = phone
            .read_page(row.id, Some(row.revision), row.offset)
            .unwrap();
        assert_eq!(page.passages[0].text, "cross platform");
        let query = kernel::ClientQuery::Search(serde_json::json!({"text":"cross platform"}));
        let reply = phone.query(encode(&query).unwrap()).unwrap();
        assert_eq!(reply, encode(&mac.query(query).unwrap()).unwrap());
        assert!(
            phone
                .query(
                    r#"{"operation":"create","arguments":{"kind":"note","text":"denied"}}"#.into()
                )
                .is_err()
        );
    }

    fn save_photo(store: &Store, path: &Path, request_id: &str) -> Result<String> {
        store.save_capture(
            serde_json::json!({
                "payload_version": 1,
                "id": "01950000-0000-7000-8000-000000000001",
                "origin_device": "01950000-0000-7000-8000-000000000002",
                "captured_at": "2026-01-01T00:00:00Z",
                "metadata": {},
                "assets": [{
                    "position": 0,
                    "role": "attachment",
                    "media_type": "image/jpeg",
                    "size_bytes": 0,
                    "digest": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
                }]
            })
            .to_string(),
            vec![path.to_str().unwrap().into()],
            request_id.into(),
        )
    }

    #[test]
    fn rejects_paths_outside_staging_and_parent_components() {
        let library = tempfile::tempdir().unwrap();
        let store = Store::init(library.path().to_str().unwrap().into()).unwrap();
        let staging = library.path().join("staging");
        let valid = staging.join("photo");
        let outside = library.path().join("photo");
        fs::write(&valid, b"").unwrap();
        fs::write(&outside, b"").unwrap();

        for path in [outside, staging.join("../staging/photo")] {
            assert!(matches!(
                save_photo(&store, &path, "invalid-photo"),
                Err(BridgeError::Invalid { .. })
            ));
        }
        save_photo(&store, &valid, "save-photo").unwrap();
    }

    #[test]
    fn replays_after_removing_staged_media() {
        let library = tempfile::tempdir().unwrap();
        let store = Store::init(library.path().to_str().unwrap().into()).unwrap();
        let photo = library.path().join("staging/photo");
        fs::write(&photo, b"").unwrap();
        let saved = save_photo(&store, &photo, "save-photo").unwrap();
        fs::remove_file(&photo).unwrap();

        assert_eq!(save_photo(&store, &photo, "save-photo").unwrap(), saved);
    }

    #[cfg(unix)]
    #[test]
    fn accepts_staged_paths_under_an_alias_of_the_library_root() {
        let parent = tempfile::tempdir().unwrap();
        let real = parent.path().join("real");
        fs::create_dir(&real).unwrap();
        let alias = parent.path().join("alias");
        std::os::unix::fs::symlink(&real, &alias).unwrap();
        let root = alias.join("library");
        let store = Store::init(root.to_str().unwrap().into()).unwrap();
        let photo = root.join("staging/photo");
        fs::write(&photo, b"").unwrap();

        save_photo(&store, &photo, "save-photo").unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinks_even_when_they_point_inside_staging() {
        use std::os::unix::fs::symlink;

        let library = tempfile::tempdir().unwrap();
        let store = Store::init(library.path().to_str().unwrap().into()).unwrap();
        let staging = library.path().join("staging");
        fs::create_dir(staging.join("draft")).unwrap();
        fs::write(staging.join("draft/photo"), b"").unwrap();
        symlink("draft/photo", staging.join("link")).unwrap();
        symlink("draft", staging.join("alias")).unwrap();
        for path in ["link", "alias/photo"] {
            assert!(matches!(
                save_photo(&store, &staging.join(path), "invalid-photo"),
                Err(BridgeError::Invalid { .. })
            ));
        }
        fs::rename(&staging, library.path().join("other")).unwrap();
        symlink("other", &staging).unwrap();
        assert!(matches!(
            save_photo(&store, &staging.join("draft/photo"), "invalid-photo"),
            Err(BridgeError::Invalid { .. })
        ));
    }
}
