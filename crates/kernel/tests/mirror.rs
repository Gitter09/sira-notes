use kernel::{ClientQuery, Library, Mirror};
use serde_json::{Value, json};
fn sync(mac: &Library, phone: &mut Mirror) -> Vec<u8> {
    let req = phone.inventory().unwrap();
    let delta = kernel::MirrorFeed::default().delta(mac, &req).unwrap();
    phone.apply(&delta).unwrap();
    delta
}
fn search(phone: &Mirror, text: &str) -> Value {
    phone
        .query(ClientQuery::Search(json!({"text":text})))
        .unwrap()
        .result
}
#[test]
fn incremental_refresh_is_atomic_scoped_and_removes_hidden_descendants() {
    let dir = tempfile::tempdir().unwrap();
    let mut mac = Library::init(dir.path().join("mac")).unwrap();
    let id = mac.id().unwrap();
    let path = dir.path().join("phone");
    let mut phone = Mirror::open(&path, &id).unwrap();
    let note=mac.operate("create",json!({"kind":"note","text":"needle private paragraph","client_id":"mac","request_id":"private-receipt-key"})).unwrap();
    let first = sync(&mac, &mut phone);
    assert!(!String::from_utf8_lossy(&first).contains("private-receipt-key"));
    assert_eq!(
        search(&phone, "needle")["items"][0]["parent_id"],
        note["id"]
    );
    let empty = sync(&mac, &mut phone);
    assert!(empty.len() < first.len());
    mac.operate(
        "create",
        json!({"kind":"concept","title":"incremental","client_id":"mac","request_id":"next"}),
    )
    .unwrap();
    let mut feed = kernel::MirrorFeed::default();
    assert_eq!(
        feed.delta(&mac, &phone.checkpoint().unwrap())
            .unwrap_err()
            .code(),
        "not_found"
    );
    let delta = feed.delta(&mac, &phone.inventory().unwrap()).unwrap();
    assert!(feed.delta(&mac, &phone.checkpoint().unwrap()).is_err());
    assert!(!String::from_utf8_lossy(&delta).contains("needle private"));
    assert!(phone.apply(&delta[..delta.len() / 2]).is_err());
    let mut damaged: Value = serde_json::from_slice(&delta).unwrap();
    damaged["target"] = json!("wrong");
    assert!(phone.apply(&serde_json::to_vec(&damaged).unwrap()).is_err());
    damaged["format"] = json!(99);
    assert_eq!(
        phone
            .apply(&serde_json::to_vec(&damaged).unwrap())
            .unwrap_err()
            .code(),
        "unsupported_version"
    );
    drop(phone);
    let mut phone = Mirror::open(&path, &id).unwrap();
    assert_eq!(search(&phone, "incremental")["items"], json!([]));
    phone.apply(&delta).unwrap();
    assert!(phone.apply(&first).is_err());
    let other = Library::init(dir.path().join("other")).unwrap();
    assert!(feed.delta(&other, &phone.inventory().unwrap()).is_err());
    assert!(Mirror::open(&path, &other.id().unwrap()).is_err());
    mac.operate("update",json!({"action":"trash","id":note["id"],"expected_version":1,"request_id":"trash","client_id":"mac"})).unwrap();
    let removal = sync(&mac, &mut phone);
    assert!(!String::from_utf8_lossy(&removal).contains("needle private"));
    assert_eq!(search(&phone, "needle")["items"], json!([]));
    assert!(
        phone
            .query(ClientQuery::Read(json!({"id":note["block_id"]})))
            .is_err()
    );
}
#[test]
fn media_requires_visibility_and_verified_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let mut mac = Library::init(dir.path().join("mac")).unwrap();
    let mut phone = Mirror::open(&dir.path().join("phone"), &mac.id().unwrap()).unwrap();
    let media =
        kernel::CaptureManifest::parse(include_str!("../../../fixtures/capture-media-v1.json"))
            .unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/media");
    let paths = [root.join("photo.png"), root.join("audio.wav")];
    mac.save_capture(&media, &paths, "media").unwrap();
    sync(&mac, &mut phone);
    let hash = &media.assets[0].digest;
    assert!(phone.asset_path(hash).is_err());
    assert!(phone.cache_asset(hash, &paths[1]).is_err());
    phone.cache_asset(hash, &paths[0]).unwrap();
    let local = phone.asset_path(hash).unwrap();
    assert_eq!(
        std::fs::read(&local).unwrap(),
        std::fs::read(&paths[0]).unwrap()
    );
    assert!(mac.mirror_asset(hash).is_ok());
    mac.operate("update",json!({"action":"trash","id":media.id,"expected_version":1,"client_id":"owner","request_id":"trash"})).unwrap();
    assert!(mac.mirror_asset(hash).is_err());
    sync(&mac, &mut phone);
    assert!(!local.exists());
}
