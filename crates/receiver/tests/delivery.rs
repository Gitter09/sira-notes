use std::io::{self, Read};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use kernel::{Asset, CaptureManifest, Library, Receipt};
use receiver::delivery::Delivery;
use serde_json::{Value, json};
use tempfile::TempDir;

const ORIGIN: &str = "01944160-0000-7000-8000-000000000002";
const OTHER: &str = "01944160-0000-7000-8000-000000000009";
const MAX_ASSET: u64 = 256 * 1024 * 1024;
const PHOTO: &[u8] = include_bytes!("../../../fixtures/media/photo.png");
const AUDIO: &[u8] = include_bytes!("../../../fixtures/media/audio.wav");

fn media() -> CaptureManifest {
    CaptureManifest::parse(include_str!("../../../fixtures/capture-media-v1.json")).unwrap()
}

fn setup() -> (TempDir, Delivery) {
    let dir = tempfile::tempdir().unwrap();
    let store = Library::init(dir.path().join("library")).unwrap();
    let receiver = Delivery::new(store, dir.path().join("receiver")).unwrap();
    (dir, receiver)
}

fn send(d: &mut Delivery, method: &str, path: &str, mut body: &[u8]) -> Result<Value, u16> {
    d.request(ORIGIN, method, path, Some(body.len() as u64), &mut body)
}

fn offer(d: &mut Delivery, m: &CaptureManifest) -> Result<Value, u16> {
    send(d, "POST", "/v1/offers", &serde_json::to_vec(m).unwrap())
}

fn offer_path(offer: &Value) -> String {
    format!("/v1/offers/{}", offer["offer_id"].as_str().unwrap())
}

#[test]
fn resumes_after_interrupted_upload_and_receiver_restart() {
    let (dir, mut d) = setup();
    let m = media();
    let [photo, audio] = &m.assets[..] else {
        unreachable!()
    };
    let first = offer(&mut d, &m).unwrap();
    let base = offer_path(&first);
    let put_photo = format!("{base}/assets/{}", photo.digest);
    let put_audio = format!("{base}/assets/{}", audio.digest);
    let commit = format!("{base}/commit");
    assert_eq!(first["missing"], json!([photo.digest, audio.digest]));
    assert_eq!(send(&mut d, "PUT", &put_audio, AUDIO), Ok(json!({})));

    let mut aborted = io::repeat(0).take(3).chain(FailedRead);
    assert_eq!(
        d.request(ORIGIN, "PUT", &put_photo, None, &mut aborted),
        Err(503)
    );
    assert_eq!(
        d.request(
            ORIGIN,
            "PUT",
            &put_photo,
            Some(PHOTO.len() as u64),
            &mut &PHOTO[..3]
        ),
        Err(503)
    );
    assert_eq!(send(&mut d, "POST", &commit, b""), Err(409));
    assert!(
        Library::open(dir.path().join("library"))
            .unwrap()
            .list_inbox()
            .unwrap()
            .is_empty()
    );
    drop(d);

    let mut d = Delivery::new(
        Library::open(dir.path().join("library")).unwrap(),
        dir.path().join("receiver"),
    )
    .unwrap();
    let retry = offer(&mut d, &m).unwrap();
    assert_eq!(offer_path(&retry), base);
    assert_eq!(retry["missing"], json!([photo.digest]));
    assert_eq!(send(&mut d, "PUT", &put_photo, PHOTO), Ok(json!({})));
    let receipt = send(&mut d, "POST", &commit, b"").unwrap();
    let mut store = Library::open(dir.path().join("library")).unwrap();
    assert_eq!(store.list_inbox().unwrap()[0].id, m.id);
    for (asset, expected) in m.assets.iter().zip([PHOTO, AUDIO]) {
        assert_eq!(
            std::fs::read(dir.path().join("library/assets").join(&asset.digest)).unwrap(),
            expected
        );
    }
    drop(d);
    store
        .file_capture(&m.id, 1, "file-delivered-capture")
        .unwrap();
    let mut d = Delivery::new(
        Library::open(dir.path().join("library")).unwrap(),
        dir.path().join("receiver"),
    )
    .unwrap();
    assert_eq!(offer(&mut d, &m).unwrap(), receipt);
    assert_eq!(send(&mut d, "POST", &commit, b"").unwrap(), receipt);
    assert!(store.list_inbox().unwrap().is_empty());
    let mut changed = m;
    changed.metadata["comment"] = json!("changed");
    assert_eq!(offer(&mut d, &changed), Err(409));
}

struct FailedRead;
impl Read for FailedRead {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::ErrorKind::ConnectionReset.into())
    }
}

#[test]
fn rejects_wrong_length_hash_origin_and_undeclared_asset() {
    let (_dir, mut d) = setup();
    let m = media();
    let mut bytes = serde_json::to_vec(&m).unwrap();
    assert_eq!(
        d.request(OTHER, "POST", "/v1/offers", None, &mut bytes.as_slice()),
        Err(403)
    );
    let initial = offer(&mut d, &m).unwrap();
    let base = offer_path(&initial);
    let put = format!("{base}/assets/{}", m.assets[0].digest);
    let mut photo = PHOTO;
    assert_eq!(d.request(OTHER, "PUT", &put, None, &mut photo), Err(403));
    assert_eq!(
        send(
            &mut d,
            "PUT",
            &format!("{base}/assets/{}", "0".repeat(64)),
            PHOTO
        ),
        Err(404)
    );
    assert_eq!(
        send(&mut d, "PUT", &put, &PHOTO[..PHOTO.len() - 1]),
        Err(400)
    );
    bytes = vec![0; PHOTO.len()];
    assert_eq!(send(&mut d, "PUT", &put, &bytes), Err(422));
    bytes.push(0);
    assert_eq!(
        d.request(ORIGIN, "PUT", &put, None, &mut bytes.as_slice()),
        Err(413)
    );
    assert_eq!(offer(&mut d, &m).unwrap(), initial);
}

#[test]
fn enforces_wire_and_manifest_limits_before_reading_assets() {
    let (_dir, mut d) = setup();
    let mut m = media();
    let raw = serde_json::to_vec(&m).unwrap();
    let mut padded = raw;
    padded.resize(64 * 1024, b' ');
    assert!(send(&mut d, "POST", "/v1/offers", &padded).is_ok());
    padded.push(b' ');
    assert_eq!(
        d.request(ORIGIN, "POST", "/v1/offers", None, &mut padded.as_slice()),
        Err(413)
    );
    assert_eq!(
        d.request(
            ORIGIN,
            "POST",
            "/v1/offers",
            Some(padded.len() as u64),
            &mut FailedRead
        ),
        Err(413)
    );

    m.id = "01944160-0000-7000-8000-000000000010".into();
    m.assets = (0..17)
        .map(|position| Asset {
            position,
            role: "photo".into(),
            media_type: "image/png".into(),
            size_bytes: 1,
            digest: format!("{position:064x}"),
        })
        .collect();
    assert_eq!(offer(&mut d, &m), Err(413));
    m.assets.pop();
    assert_eq!(
        offer(&mut d, &m).unwrap()["missing"]
            .as_array()
            .unwrap()
            .len(),
        16
    );

    m.id = "01944160-0000-7000-8000-000000000011".into();
    m.assets.truncate(3);
    m.assets[0].size_bytes = MAX_ASSET + 1;
    assert_eq!(offer(&mut d, &m), Err(413));
    m.assets[0].size_bytes = MAX_ASSET;
    m.assets[1].size_bytes = MAX_ASSET;
    assert_eq!(offer(&mut d, &m), Err(413));
    m.assets.pop();
    // No 512 MiB of test data is written. A small test volume may report 507.
    assert!(matches!(offer(&mut d, &m), Ok(_) | Err(507)));
}

#[test]
fn expired_staging_requires_a_fresh_offer() {
    let (dir, mut d) = setup();
    let m = media();
    let start = offer(&mut d, &m).unwrap();
    drop(d);
    let manifest = dir
        .path()
        .join("receiver/delivery")
        .join(start["offer_id"].as_str().unwrap())
        .join("manifest.json");
    std::fs::OpenOptions::new()
        .write(true)
        .open(manifest)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(2 * 24 * 3600))
        .unwrap();
    let mut d = Delivery::new(
        Library::open(dir.path().join("library")).unwrap(),
        dir.path().join("receiver"),
    )
    .unwrap();
    assert_eq!(
        send(
            &mut d,
            "POST",
            &format!("{}/commit", offer_path(&start)),
            b""
        ),
        Err(410)
    );
    assert_ne!(offer_path(&offer(&mut d, &m).unwrap()), offer_path(&start));
}

#[test]
fn simultaneous_offers_return_one_committed_receipt() {
    let (dir, d) = setup();
    let d = Mutex::new(d);
    let m = CaptureManifest::parse(include_str!("../../../fixtures/capture-v1.json")).unwrap();
    let both_offered = std::sync::Barrier::new(2);
    let first = std::thread::scope(|s| {
        let retry = || {
            let offered = offer(&mut d.lock().unwrap(), &m);
            both_offered.wait();
            let path = offer_path(&offered.unwrap());
            let receipt = send(
                &mut d.lock().unwrap(),
                "POST",
                &format!("{path}/commit"),
                b"",
            )
            .unwrap();
            (path, receipt)
        };
        let a = s.spawn(retry);
        let b = s.spawn(retry);
        let first = a.join().unwrap();
        assert_eq!(first, b.join().unwrap());
        first.1
    });
    let receipt: Receipt = serde_json::from_value(first["receipt"].clone()).unwrap();
    let expected: Receipt =
        serde_json::from_str(include_str!("../../../fixtures/receipt-v1.json")).unwrap();
    let store = Library::open(dir.path().join("library")).unwrap();
    assert_eq!(receipt.destination_library, store.id().unwrap());
    assert_eq!(receipt.manifest_digest, expected.manifest_digest);
    assert_eq!(receipt.manifest_digest, m.digest().unwrap());
    assert_eq!(receipt.capture_id, expected.capture_id);
    assert_eq!(receipt.origin_device, expected.origin_device);
    assert_eq!(receipt.committed_sequence, expected.committed_sequence);
    assert_eq!(store.list_inbox().unwrap().len(), 1);
}
