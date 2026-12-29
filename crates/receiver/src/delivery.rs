use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use fs2::FileExt;
use kernel::{Asset, CaptureManifest, Error, Library, Receipt};
use openssl::sha::Sha256;
use serde_json::{Value, json};
use uuid::Uuid;

const MANIFEST_LIMIT: u64 = 64 * 1024;
const INVENTORY_LIMIT: u64 = 32 * 1024 * 1024;
const ASSET_LIMIT: u64 = 256 * 1024 * 1024;
const OFFER_LIMIT: u64 = 512 * 1024 * 1024;
const OFFER_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const MANIFEST: &str = "manifest.json";

pub struct Delivery {
    store: Library,
    feed: kernel::MirrorFeed,
    root: PathBuf,
    offers: HashMap<Uuid, Offer>,
    _lock: File,
}

struct Offer {
    manifest: CaptureManifest,
    digest: String,
    created: SystemTime,
}

type Response = Result<Value, u16>;

pub(crate) enum MirrorBody {
    Json(Vec<u8>),
    Asset(File, u64),
}

impl Delivery {
    pub(crate) fn mirror(
        &mut self,
        method: &str,
        path: &str,
        length: Option<u64>,
        body: &mut dyn Read,
    ) -> Result<MirrorBody, u16> {
        if method != "POST" {
            return Err(404);
        }
        if path == "/v1/mirror" {
            let len = length.ok_or(411_u16)?;
            if len > INVENTORY_LIMIT {
                return Err(413);
            }
            let mut inventory = Vec::new();
            body.read_to_end(&mut inventory).map_err(disk_status)?;
            if inventory.len() as u64 != len {
                return Err(400);
            }
            return self
                .feed
                .delta(&self.store, &inventory)
                .map(MirrorBody::Json)
                .map_err(|err| match err {
                    Error::NotFound(_) => 428,
                    other => kernel_status(other),
                });
        }
        let digest = path.strip_prefix("/v1/mirror/assets/").ok_or(404_u16)?;
        if length.unwrap_or(0) != 0 {
            return Err(400);
        }
        let file = self.store.mirror_asset(digest).map_err(kernel_status)?;
        let len = file.metadata().map_err(disk_status)?.len();
        Ok(MirrorBody::Asset(file, len))
    }
    pub fn new(store: Library, root: PathBuf) -> anyhow::Result<Self> {
        let root = root.join("delivery");
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&root)?;
        anyhow::ensure!(
            fs::symlink_metadata(&root)?.is_dir(),
            "delivery staging is not a directory"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
        }
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("lock"))?;
        FileExt::try_lock_exclusive(&lock)?;
        let mut offers = HashMap::new();
        for entry in root.read_dir()? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let path = entry.path();
            if name.starts_with(".offer-") {
                fs::remove_dir_all(&path)?;
                continue;
            }
            let Some(id) = offer_id(name) else { continue };
            let meta = fs::symlink_metadata(path.join(MANIFEST))?;
            let created = meta.modified()?;
            if !meta.is_file() || meta.len() > MANIFEST_LIMIT || expired(created) {
                fs::remove_dir_all(&path)?;
                continue;
            }
            let manifest = CaptureManifest::parse(&fs::read_to_string(path.join(MANIFEST))?)?;
            validate_sizes(&manifest).map_err(|_| anyhow::anyhow!("invalid staged offer"))?;
            for part in path.read_dir()? {
                let part = part?;
                if part.file_name().to_string_lossy().starts_with(".upload-") {
                    fs::remove_file(part.path())?;
                }
            }
            offers.insert(
                id,
                Offer {
                    digest: manifest.digest()?,
                    manifest,
                    created,
                },
            );
        }
        Ok(Self {
            store,
            feed: kernel::MirrorFeed::default(),
            root,
            offers,
            _lock: lock,
        })
    }

    /// `origin` is the enrolled identity authenticated by the HTTPS server.
    /// `body` supplies only the decoded request body, ending at its framing boundary.
    pub fn request(
        &mut self,
        origin: &str,
        method: &str,
        path: &str,
        length: Option<u64>,
        body: &mut dyn Read,
    ) -> Result<Value, u16> {
        self.expire()?;
        if method == "POST" && path == "/v1/offers" {
            return self.offer(origin, length, body);
        }
        let mut segments = path.strip_prefix("/v1/offers/").ok_or(404_u16)?.split('/');
        let id = segments.next().and_then(offer_id).ok_or(404_u16)?;
        let action = segments.next().ok_or(404_u16)?;
        let digest = segments.next();
        if segments.next().is_some() {
            return Err(404);
        }
        let offer = self.offers.get(&id).ok_or(410_u16)?;
        if offer.manifest.origin_device != origin {
            return Err(403);
        }
        let dir = self.root.join(id.to_string());
        match (method, action, digest) {
            ("PUT", "assets", Some(digest)) => {
                let asset = offer
                    .manifest
                    .assets
                    .iter()
                    .find(|asset| asset.digest == digest)
                    .ok_or(404_u16)?;
                upload(&dir, asset, length, body)
            }
            ("POST", "commit", None) => {
                if length.is_some_and(|n| n != 0) || read_chunk(body, &mut [0])? != 0 {
                    return Err(400);
                }
                if let Some(receipt) = self
                    .store
                    .existing_receipt(&offer.manifest)
                    .map_err(kernel_status)?
                {
                    return receipt_response(receipt);
                }
                let mut files = Vec::with_capacity(offer.manifest.assets.len());
                for asset in &offer.manifest.assets {
                    let path = dir.join(&asset.digest);
                    if !is_complete(&path, asset)? {
                        return Err(409);
                    }
                    files.push(path);
                }
                let receipt = self
                    .store
                    .import_capture(&offer.manifest, &files)
                    .map_err(kernel_status)?;
                // An old offer ID still resolves to its durable receipt until expiry.
                for path in files {
                    let _ = fs::remove_file(path);
                }
                receipt_response(receipt)
            }
            _ => Err(404),
        }
    }

    fn offer(&mut self, origin: &str, length: Option<u64>, body: &mut dyn Read) -> Response {
        if length.is_some_and(|n| n > MANIFEST_LIMIT) {
            return Err(413);
        }
        let mut bytes = Vec::new();
        body.take(MANIFEST_LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| 503_u16)?;
        let size = bytes.len() as u64;
        if size > MANIFEST_LIMIT {
            return Err(413);
        }
        if let Some(length) = length {
            if size < length {
                return Err(503);
            }
            if size > length {
                return Err(400);
            }
        }
        let json = std::str::from_utf8(&bytes).map_err(|_| 400_u16)?;
        let manifest = CaptureManifest::parse(json).map_err(kernel_status)?;
        if manifest.origin_device != origin {
            return Err(403);
        }
        validate_sizes(&manifest)?;
        if let Some(receipt) = self
            .store
            .existing_receipt(&manifest)
            .map_err(kernel_status)?
        {
            return receipt_response(receipt);
        }
        let digest = manifest.digest().map_err(kernel_status)?;
        // ponytail: one scan of the pending offers; index by capture only if this grows.
        if let Some((&id, offer)) = self.offers.iter().find(|(_, offer)| {
            offer.manifest.origin_device == origin && offer.manifest.id == manifest.id
        }) {
            if offer.digest != digest {
                return Err(409);
            }
            return offer_response(id, &offer.manifest, &self.root.join(id.to_string()));
        }
        let id = Uuid::new_v4();
        let dir = self.root.join(id.to_string());
        let response = offer_response(id, &manifest, &dir)?;
        let stage = tempfile::Builder::new()
            .prefix(".offer-")
            .tempdir_in(&self.root)
            .map_err(disk_status)?;
        let path = stage.path().join(MANIFEST);
        let mut file = File::create(&path).map_err(disk_status)?;
        file.write_all(&bytes).map_err(disk_status)?;
        file.sync_all().map_err(disk_status)?;
        let created = file
            .metadata()
            .and_then(|m| m.modified())
            .map_err(disk_status)?;
        fs::rename(stage.path(), dir).map_err(disk_status)?;
        self.offers.insert(
            id,
            Offer {
                manifest,
                digest,
                created,
            },
        );
        Ok(response)
    }

    fn expire(&mut self) -> Result<(), u16> {
        let mut error = None;
        self.offers.retain(|id, offer| {
            if !expired(offer.created) {
                return true;
            }
            match fs::remove_dir_all(self.root.join(id.to_string())) {
                Ok(()) => false,
                Err(err) if err.kind() == io::ErrorKind::NotFound => false,
                Err(err) => {
                    error = Some(disk_status(err));
                    true
                }
            }
        });
        error.map_or(Ok(()), Err)
    }
}

fn offer_id(value: &str) -> Option<Uuid> {
    Uuid::parse_str(value).ok().filter(|uuid| {
        uuid.get_version_num() == 4
            && uuid.hyphenated().encode_lower(&mut Uuid::encode_buffer()) == value
    })
}

fn expired(created: SystemTime) -> bool {
    created.elapsed().is_ok_and(|age| age >= OFFER_TTL)
}

fn validate_sizes(manifest: &CaptureManifest) -> Result<(), u16> {
    if manifest.assets.len() > 16 {
        return Err(413);
    }
    let mut sum = 0;
    let mut by_digest = HashMap::new();
    for asset in &manifest.assets {
        if asset.size_bytes > ASSET_LIMIT {
            return Err(413);
        }
        sum += asset.size_bytes;
        if sum > OFFER_LIMIT {
            return Err(413);
        }
        if by_digest
            .insert(asset.digest.as_str(), asset.size_bytes)
            .is_some_and(|size| size != asset.size_bytes)
        {
            return Err(400);
        }
    }
    Ok(())
}

fn offer_response(id: Uuid, manifest: &CaptureManifest, dir: &Path) -> Response {
    let mut missing = Vec::new();
    let mut needed = 0;
    for asset in &manifest.assets {
        let digest = asset.digest.as_str();
        if !missing.contains(&digest) && !is_complete(&dir.join(digest), asset)? {
            missing.push(digest);
            needed += asset.size_bytes;
        }
    }
    check_space(
        dir.parent().expect("offer paths have a staging parent"),
        needed,
    )?;
    Ok(json!({"offer_id": id.to_string(), "missing": missing}))
}

fn is_complete(path: &Path, asset: &Asset) -> Result<bool, u16> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(meta.is_file() && meta.len() == asset.size_bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(disk_status(error)),
    }
}

fn check_space(dir: &Path, needed: u64) -> Result<(), u16> {
    if needed != 0 && fs2::available_space(dir).map_err(disk_status)? < needed {
        return Err(507);
    }
    Ok(())
}

fn upload(dir: &Path, asset: &Asset, length: Option<u64>, mut body: &mut dyn Read) -> Response {
    let expected = asset.size_bytes;
    if length.is_some_and(|size| size > expected) {
        return Err(413);
    }
    if length.is_some_and(|size| size < expected) {
        return Err(400);
    }
    let path = dir.join(&asset.digest);
    let complete = is_complete(&path, asset)?;
    let mut file = if complete {
        None
    } else {
        check_space(dir, expected)?;
        Some(
            tempfile::Builder::new()
                .prefix(".upload-")
                .tempfile_in(dir)
                .map_err(disk_status)?,
        )
    };
    let mut stream = (&mut body).take(expected + 1);
    let mut buf = [0; 32 * 1024];
    let mut hasher = Sha256::new();
    let mut read = 0;
    loop {
        let size = read_chunk(&mut stream, &mut buf)?;
        if size == 0 {
            break;
        }
        read += size as u64;
        if read > expected {
            return Err(413);
        }
        hasher.update(&buf[..size]);
        if let Some(file) = file.as_mut() {
            file.write_all(&buf[..size]).map_err(disk_status)?;
        }
    }
    if read != expected {
        return Err(if length.is_some() { 503 } else { 400 });
    }
    if hex::encode(hasher.finish()) != asset.digest {
        return Err(422);
    }
    if let Some(file) = file {
        file.as_file().sync_all().map_err(disk_status)?;
        file.persist(path).map_err(|err| disk_status(err.error))?;
    }
    Ok(json!({}))
}

fn read_chunk(body: &mut dyn Read, buf: &mut [u8]) -> Result<usize, u16> {
    loop {
        match body.read(buf) {
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            result => return result.map_err(|_| 503),
        }
    }
}

fn receipt_response(receipt: Receipt) -> Response {
    Ok(json!({"receipt": serde_json::to_value(receipt).map_err(|_| 503_u16)?}))
}

fn disk_status(error: io::Error) -> u16 {
    match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => 507,
        _ => 503,
    }
}

fn kernel_status(error: Error) -> u16 {
    match error {
        Error::Conflict(_) => 409,
        Error::Invalid(_) | Error::Unsupported(_) | Error::Json(_) => 400,
        Error::Corrupt(_) => 422,
        Error::Io(error) => disk_status(error),
        // SQLITE_FULL has the stable primary error code 13.
        Error::Sql(error)
            if error
                .sqlite_error()
                .is_some_and(|e| e.extended_code.get() & 0xff == 13) =>
        {
            507
        }
        _ => 503,
    }
}
