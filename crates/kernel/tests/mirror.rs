use kernel::{ClientQuery, Library, Mirror, MirrorFeed, MirrorUpdate};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::fs;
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
fn collection_scope_survives_refresh_and_pins_thoughts() -> kernel::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut mac = Library::init(dir.path().join("mac"))?;
    let mut phone = Mirror::open(&dir.path().join("mirror"), &mac.id()?)?;
    let mut queue = Library::init(dir.path().join("queue"))?;
    let note = mac.operate(
        "create",
        json!({"client_id":"m","request_id":"a","kind":"note","title":"DNS","text":"old address"}),
    )?;
    mac.operate("create",json!({"client_id":"m","request_id":"b","kind":"note","title":"Outside","text":"old address"}))?;
    let collection = mac.operate(
        "create",
        json!({"client_id":"m","request_id":"c","kind":"collection","title":"Networking"}),
    )?;
    let scope = collection["id"].as_str();
    mac.operate("update",json!({"client_id":"m","request_id":"d","action":"collection","id":scope,"expected_version":1,"op":"membership","object_id":note["id"],"enabled":true}))?;
    sync(&mac, &mut phone);
    let rows = phone
        .collection_shelf("old address", None, None, scope)?
        .rows;
    assert_eq!(rows.len(), 1);
    let page = phone.read_page(&rows[0].id, Some(&rows[0].revision), 0)?;
    let capture = kernel::CaptureManifest::parse(&json!({"payload_version":1,"id":"01950000-0000-7000-8000-000000000011","origin_device":queue.id()?,"captured_at":"2026-12-30T00:00:00Z","assets":[],"metadata":{"comment":"Check TTL","passage":{"library_id":mac.id()?,"object_id":rows[0].id,"revision_id":page.revision,"anchor":page.passages[0].anchor,"quote":"old address","locator":"Paragraph 1"}}}).to_string())?;
    queue.save_capture(&capture, &[], "thought")?;
    let other = "01950000-0000-7000-8000-000000000012";
    assert!(!queue.claim_transfer(&capture.id, other, true)?);
    assert!(queue.assign_destination(&capture.id, other).is_err());
    let mut foreign = Library::init(dir.path().join("foreign"))?;
    assert!(foreign.import_capture(&capture, &[]).is_err());
    assert!(foreign.inbox_page(false, 0)?.is_empty());
    mac.operate("update",json!({"client_id":"m","request_id":"e","action":"edit","id":note["id"],"expected_version":1,"title":"Changed"}))?;
    mac.operate(
        "update",
        json!({"client_id":"m","request_id":"f","action":"trash","id":scope,"expected_version":2}),
    )?;
    sync(&mac, &mut phone);
    assert!(
        phone
            .collection_shelf("", None, None, scope)?
            .rows
            .is_empty()
    );
    assert_eq!(phone.shelf("old address", None, None)?.rows.len(), 2);
    mac.import_capture(&capture, &[])?;
    mac.import_capture(&capture, &[])?;
    let items = mac.inbox_page(false, 0)?;
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].passage.as_deref(),
        Some("old address\nDNS · Revision 1 · Paragraph 1")
    );
    let mut mismatch = capture.clone();
    mismatch.id = "01950000-0000-7000-8000-000000000013".into();
    mismatch.metadata["passage"]["quote"] = json!("not in the original");
    mac.import_capture(&mismatch, &[])?;
    assert!(
        mac.inbox_page(false, 0)?[0]
            .passage
            .as_deref()
            .unwrap()
            .contains("Original unavailable")
    );
    Ok(())
}

#[test]
fn typed_shelf_pins_the_matching_passage_and_restarts_after_refresh() -> kernel::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut mac = Library::init(dir.path().join("mac"))?;
    let mut phone = Mirror::open(&dir.path().join("phone"), &mac.id()?)?;
    assert!(phone.shelf("", None, None)?.refreshed_at.is_none());
    let note = mac.operate(
        "create",
        json!({
            "client_id":"reader","request_id":"note","kind":"note","title":"Study","text":"Opening"
        }),
    )?;
    let id = note["id"].as_str().unwrap();
    mac.operate("create", json!({
        "client_id":"reader","request_id":"insert","kind":"block",
        "parent_id":id,"expected_version":1,"position":1,"style":"paragraph","text":"Unusual phrase"
    }))?;
    for position in 2..=24 {
        mac.operate("create", json!({
            "client_id":"reader","request_id":format!("insert-{position}"),"kind":"block",
            "parent_id":id,"expected_version":position,"position":position,"text":format!("Paragraph {position}")
        }))?;
    }
    for i in 0..25 {
        mac.operate("create", json!({
            "client_id":"reader","request_id":format!("board-{i}"),"kind":"board","title":format!("Board {i}")
        }))?;
    }
    sync(&mac, &mut phone);
    let rows = phone.shelf("unusual phrase", Some("note"), None)?.rows;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!((row.id.as_str(), row.offset), (id, 1));
    let page = phone.read_page(id, Some(&row.revision), row.offset)?;
    assert_eq!(page.passages[page.focus as usize].text, "Unusual phrase");
    assert_eq!(page.previous, None);
    let last = phone.read_page(id, Some(&row.revision), 23)?;
    assert_eq!(last.passages[last.focus as usize].text, "Paragraph 23");
    assert_eq!(last.previous, Some(0));
    assert_eq!(page.next, Some(20));
    assert_eq!(last.passages[0].text, "Paragraph 20");
    assert_eq!(page.passages.last().unwrap().text, "Paragraph 19");
    assert_eq!(last.next, None);
    let old = phone.read_page(id, note["revision_id"].as_str(), 0)?;
    assert_eq!(old.passages.len(), 1);
    assert_eq!(old.passages[0].text, "Opening");
    assert!(matches!(
        phone.read_page(id, Some("missing"), 0),
        Err(kernel::Error::NotFound(_))
    ));
    let first = phone.shelf("", None, None)?;
    let cursor = first.next.as_deref().unwrap();
    assert!(first.refreshed_at.is_some());
    let second = phone.shelf("", None, Some(cursor))?;
    assert!(!second.restarted);
    assert_eq!(first.rows.len(), 20);
    assert!(!second.rows.is_empty() && second.next.is_none());
    assert!(
        second
            .rows
            .iter()
            .all(|row| !first.rows.iter().any(|prior| prior.id == row.id))
    );
    assert!(phone.shelf("", Some("board"), Some(cursor))?.restarted);
    mac.operate(
        "create",
        json!({
            "client_id":"reader","request_id":"later","kind":"board","title":"Later"
        }),
    )?;
    sync(&mac, &mut phone);
    let restarted = phone.shelf("", None, Some(cursor))?;
    assert!(restarted.restarted);
    assert_eq!(restarted.rows[0].title, "Later");
    Ok(())
}

#[test]
fn typed_reader_opens_boards_conversations_and_source_locators() -> kernel::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut mac = Library::init(dir.path().join("mac"))?;
    let mut phone = Mirror::open(&dir.path().join("phone"), &mac.id()?)?;
    let excerpt = mac.operate(
        "capture",
        json!({
            "client_id":"reader","request_id":"video","kind":"source",
            "url":"https://example.org/video","media_kind":"video",
            "selector":{"v":1,"kind":"time","start_ms":1122000},"comment":"A useful timestamp"
        }),
    )?;
    let exchange = mac.operate("capture", json!({
        "client_id":"reader","request_id":"exchange","kind":"conversation",
        "host":"omp","profile":"test","session_id":"thread",
        "messages":[{"entry_id":"q","role":"user","text":"First question","gap":false},
            {"entry_id":"a","parent_key":"q","role":"assistant","text":"A useful answer","gap":false}]
    }))?;
    let board = mac.operate(
        "create",
        json!({
            "client_id":"reader","request_id":"board","kind":"board","title":"Research"
        }),
    )?;
    mac.operate(
        "update",
        json!({
            "client_id":"reader","request_id":"place","action":"board","op":"place",
            "id":board["id"],"expected_version":1,"object_id":exchange["id"],"x":0,"y":0
        }),
    )?;
    sync(&mac, &mut phone);
    let exchange_id = exchange["id"].as_str().unwrap();
    let row = phone
        .shelf("useful answer", Some("conversation"), None)?
        .rows
        .remove(0);
    assert_eq!((row.id.as_str(), row.offset), (exchange_id, 1));
    let page = phone.read_page(&row.id, Some(&row.revision), row.offset)?;
    assert_eq!(page.passages[page.focus as usize].text, "A useful answer");
    assert_eq!(page.passages[page.focus as usize].locator, "assistant");
    let board = phone.read_page(board["id"].as_str().unwrap(), None, 0)?;
    assert_eq!(board.passages[0].locator, "(0, 0)");
    assert!(!board.passages[0].text.is_empty());
    let row = phone
        .shelf("useful timestamp", Some("source"), None)?
        .rows
        .remove(0);
    assert_eq!(row.id, excerpt["id"].as_str().unwrap());
    let page = phone.read_page(&row.id, Some(&row.revision), row.offset)?;
    assert_eq!(
        page.passages[0].locator,
        "https://example.org/video · 18:42"
    );
    Ok(())
}

#[test]
fn edit_batches_match_full_projection_across_loss_restart_and_trash() {
    let dir = tempfile::tempdir().unwrap();
    let mut mac = Library::init(dir.path().join("mac")).unwrap();
    let library = mac.id().unwrap();
    let path = dir.path().join("phone");
    let mut phone = Mirror::open(&path, &library).unwrap();
    let mut feed = MirrorFeed::default();
    let note = mac
        .operate(
            "create",
            json!({"kind":"note","text":"before","client_id":"mac","request_id":"note"}),
        )
        .unwrap();
    let concept = mac
        .operate(
            "create",
            json!({"kind":"concept","title":"Cache","client_id":"mac","request_id":"concept"}),
        )
        .unwrap();
    phone
        .apply(&feed.delta(&mac, &phone.checkpoint().unwrap()).unwrap())
        .unwrap();
    let base = phone.checkpoint().unwrap();
    for version in 1..=2 {
        mac.operate("update", json!({"action":"edit","id":note["block_id"],"expected_version":version,
            "note_version":version,"text":format!("Resolver {version}"),"refs":[{"start_byte":0,"end_byte":8,"target_id":concept["id"]}],
            "client_id":"another","request_id":version.to_string()})).unwrap();
    }
    mac.operate("update",json!({"action":"edit","id":note["id"],"expected_version":3,"title":"Revised","client_id":"mac","request_id":"title"})).unwrap();
    let patch = feed.delta(&mac, &base).unwrap();
    let mut damaged: Value = serde_json::from_slice(&patch).unwrap();
    assert_eq!(damaged["format"], 2);
    damaged["add"].as_array_mut().unwrap().pop();
    assert!(phone.apply(&serde_json::to_vec(&damaged).unwrap()).is_err());
    assert_eq!(phone.checkpoint().unwrap(), base);
    assert!(matches!(
        feed.delta(&mac, &base),
        Err(kernel::Error::NotFound(_))
    ));
    phone.apply(&patch).unwrap();
    assert!(phone.apply(&patch).is_err());
    drop(phone);
    let mut phone = Mirror::open(&path, &library).unwrap();
    assert_eq!(
        search(&phone, "Resolver")["items"][0]["id"],
        note["block_id"]
    );
    assert_eq!(search(&phone, "Revised")["items"][0]["id"], note["id"]);
    let mut reference = Mirror::open(&dir.path().join("full"), &library).unwrap();
    sync(&mac, &mut reference);
    assert_eq!(phone.inventory().unwrap(), reference.inventory().unwrap());
    let key = phone.checkpoint().unwrap();
    let noop = feed.delta(&mac, &key).unwrap();
    phone.apply(&noop).unwrap();
    assert_eq!(phone.checkpoint().unwrap(), key);
    mac.operate("update",json!({"action":"edit","id":concept["id"],"expected_version":1,"title":"Updated","client_id":"mac","request_id":"concept-edit"})).unwrap();
    let lost = feed.delta(&mac, &key).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&lost).unwrap()["format"], 2);
    let mut restarted = MirrorFeed::default();
    assert!(matches!(
        restarted.delta(&mac, &key),
        Err(kernel::Error::NotFound(_))
    ));
    phone
        .apply(&restarted.delta(&mac, &phone.inventory().unwrap()).unwrap())
        .unwrap();
    assert!(phone.apply(&lost).is_err());
    assert_eq!(search(&phone, "Updated")["items"][0]["id"], concept["id"]);
    mac.operate("update",json!({"action":"edit","id":note["id"],"expected_version":4,"title":"Hidden","client_id":"mac","request_id":"hide-title"})).unwrap();
    mac.operate("update",json!({"action":"trash","id":note["id"],"expected_version":5,"client_id":"mac","request_id":"trash"})).unwrap();
    let removal = restarted.delta(&mac, &phone.checkpoint().unwrap()).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&removal).unwrap()["format"],
        1
    );
    assert!(!String::from_utf8_lossy(&removal).contains("Hidden"));
    phone.apply(&removal).unwrap();
    assert_eq!(search(&phone, "Resolver")["items"], json!([]));
    sync(&mac, &mut reference);
    assert_eq!(phone.inventory().unwrap(), reference.inventory().unwrap());
}

#[test]
fn legacy_checkpoint_and_large_batches_use_full_comparison() -> kernel::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut mac = Library::init(dir.path().join("mac"))?;
    let id = mac.id()?;
    let path = dir.path().join("mirror");
    let mut phone = Mirror::open(&path, &id)?;
    let mut feed = MirrorFeed::default();
    let item = mac.operate(
        "create",
        json!({"kind":"concept","title":"Initial","client_id":"local","request_id":"initial"}),
    )?;
    phone.apply(&feed.delta(&mac, &phone.checkpoint()?)?)?;
    drop(phone);
    // A v1 writer assigned unrelated search rowids and persisted a plain digest.
    let db = Connection::open(path.join("mirror.sqlite3"))?;
    db.execute_batch(
        "UPDATE search_fts SET rowid=rowid+1000;
        INSERT OR REPLACE INTO checkpoint SELECT * FROM checkpoint;",
    )?;
    let old: String = db.query_row("SELECT digest FROM checkpoint", [], |r| r.get(0))?;
    drop(db);
    let mut phone = Mirror::open(&path, &id)?;
    let mut version = 1;
    for (count, format) in [(1, 1), (256, 2), (257, 1)] {
        for _ in 0..count {
            mac.operate("update",json!({"action":"edit","id":item["id"],"expected_version":version,
                "title":format!("Resolver{version}"),"client_id":"local","request_id":version.to_string()}))?;
            version += 1;
        }
        let key = if count == 1 {
            serde_json::to_vec(&old)?
        } else {
            phone.checkpoint()?
        };
        let patch = feed.delta(&mac, &key)?;
        assert_eq!(serde_json::from_slice::<Value>(&patch)?["format"], format);
        phone.apply(&patch)?;
        assert_eq!(
            search(&phone, &format!("Resolver{}", version - 1))["items"][0]["id"],
            item["id"]
        );
        assert_eq!(search(&phone, "Initial")["items"], json!([]));
        let mut full = Mirror::open(&dir.path().join(count.to_string()), &id)?;
        sync(&mac, &mut full);
        assert_eq!(phone.inventory()?, full.inventory()?);
    }
    Ok(())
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
    let shelf = phone.shelf("", Some("capture"), None).unwrap();
    assert_eq!(shelf.rows[0].id, media.id);
    let page = phone
        .read_page(&media.id, Some(&shelf.rows[0].revision), 0)
        .unwrap();
    assert!(
        page.passages
            .iter()
            .any(|p| p.digest.as_deref() == Some(hash.as_str()))
    );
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
    // A directory where the stale file was makes unlink fail even when run as root.
    fs::remove_file(&local).unwrap();
    fs::create_dir(&local).unwrap();
    let delta = MirrorFeed::default()
        .delta(&mac, &phone.inventory().unwrap())
        .unwrap();
    assert_eq!(phone.apply(&delta).unwrap(), MirrorUpdate::CleanupPending);
    let checkpoint = phone.checkpoint().unwrap();
    assert!(phone.asset_path(hash).is_err());
    drop(phone);
    let mut phone = Mirror::open(&dir.path().join("phone"), &mac.id().unwrap()).unwrap();
    assert_eq!(phone.checkpoint().unwrap(), checkpoint);
    assert!(phone.asset_path(hash).is_err());
    let unchanged = MirrorFeed::default()
        .delta(&mac, &phone.inventory().unwrap())
        .unwrap();
    assert_eq!(
        phone.apply(&unchanged).unwrap(),
        MirrorUpdate::CleanupPending
    );
    drop(phone);
    fs::remove_dir(&local).unwrap();
    fs::copy(&paths[0], &local).unwrap();
    let phone = Mirror::open(&dir.path().join("phone"), &mac.id().unwrap()).unwrap();
    assert_eq!(phone.checkpoint().unwrap(), checkpoint);
    assert!(!local.exists());
}

#[test]
fn previous_schema_reindexes_offline_and_preserves_pending_originals() {
    let dir = tempfile::tempdir().unwrap();
    let mut mac = Library::init(dir.path().join("mac")).unwrap();
    let id = mac.id().unwrap();
    let path = dir.path().join("mirror");
    let queue = dir.path().join("captures");
    let mut local = Library::init(&queue).unwrap();
    let media =
        kernel::CaptureManifest::parse(include_str!("../../../fixtures/capture-media-v1.json"))
            .unwrap();
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/media");
    local
        .save_capture(
            &media,
            &[fixtures.join("photo.png"), fixtures.join("audio.wav")],
            "local",
        )
        .unwrap();
    drop(local);
    let mut phone = Mirror::open(&path, &id).unwrap();
    mac.operate(
        "create",
        json!({"kind":"note","text":"offline needle","client_id":"mac","request_id":"one"}),
    )
    .unwrap();
    sync(&mac, &mut phone);
    let checkpoint = phone.checkpoint().unwrap();
    drop(phone);

    // Reconstruct the v3 projection, including its three-column FTS index.
    let database = path.join("mirror.sqlite3");
    Connection::open(&database).unwrap().execute_batch(
        "DROP VIEW live_types; DROP VIEW live_values; DROP VIEW live_aliases;
         DROP VIEW canonical; DROP VIEW hidden_objects; DROP TABLE merges;
         DROP TABLE property_values; DROP TABLE object_types; DROP TABLE type_properties;
         DROP TABLE properties; DROP TABLE aliases; DROP TABLE search_fts;
         CREATE VIRTUAL TABLE search_fts USING fts5(object_id UNINDEXED,title,body,tokenize='unicode61');
         ALTER TABLE outbox DROP COLUMN frozen;
         PRAGMA user_version=3;"
    ).unwrap();
    assert!(Mirror::open(&path, &uuid::Uuid::now_v7().to_string()).is_err());
    assert_eq!(
        Connection::open(&database)
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        3
    );
    let phone = Mirror::open(&path, &id).unwrap();
    assert_eq!(phone.checkpoint().unwrap(), checkpoint);
    assert_eq!(
        search(&phone, "needle")["items"].as_array().unwrap().len(),
        1
    );
    drop(phone);

    Connection::open(&database)
        .unwrap()
        .execute_batch("PRAGMA user_version=2")
        .unwrap();
    assert_eq!(
        Mirror::open(&path, &id).err().unwrap().code(),
        "unsupported_version"
    );
    let request = Mirror::replacement_inventory(&path, &id).unwrap();
    let delta = MirrorFeed::default().delta(&mac, &request).unwrap();
    // Simulate a process dying after a complete staged commit but before publication.
    let orphan = path.join(uuid::Uuid::now_v7().to_string());
    Mirror::open(&orphan, &id).unwrap().apply(&delta).unwrap();
    assert_eq!(
        Mirror::open(&path, &id).err().unwrap().code(),
        "unsupported_version"
    );
    assert!(Mirror::replace(&path, &id, &delta[..delta.len() / 2]).is_err());
    assert!(Mirror::open(&path, &id).is_err());
    assert!(Mirror::replace(&path, &uuid::Uuid::now_v7().to_string(), &delta).is_err());
    assert_eq!(
        Mirror::replace(&path, &id, &delta).unwrap(),
        MirrorUpdate::Updated
    );
    assert!(database.exists());
    assert!(Mirror::replace(&path, &id, &delta).is_err());
    let phone = Mirror::open(&path, &id).unwrap();
    assert_eq!(phone.checkpoint().unwrap(), checkpoint);
    assert_eq!(
        search(&phone, "needle")["items"].as_array().unwrap().len(),
        1
    );
    let local = Library::open(&queue).unwrap();
    assert_eq!(
        local.pending_transfers(0, None).unwrap().ids,
        vec![media.id]
    );
    assert_eq!(
        fs::read(queue.join("assets").join(&media.assets[0].digest)).unwrap(),
        fs::read(fixtures.join("photo.png")).unwrap()
    );
}

#[test]
fn wire_limits_are_inclusive_and_oversize_cannot_replace_a_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let mut mac = Library::init(dir.path().join("mac")).unwrap();
    let id = mac.id().unwrap();
    let path = dir.path().join("mirror");
    let mut phone = Mirror::open(&path, &id).unwrap();
    mac.operate(
        "create",
        json!({"kind":"note","text":"visible","client_id":"mac","request_id":"one"}),
    )
    .unwrap();
    sync(&mac, &mut phone);
    let checkpoint = phone.checkpoint().unwrap();
    let mut inventory = phone.inventory().unwrap();
    for size in [32 * 1024 * 1024 - 1, 32 * 1024 * 1024, 32 * 1024 * 1024 + 1] {
        inventory.resize(size, b' ');
        assert_eq!(
            MirrorFeed::default().delta(&mac, &inventory).is_ok(),
            size <= 32 * 1024 * 1024
        );
    }
    drop(inventory);
    let mut delta = MirrorFeed::default()
        .delta(&mac, &phone.inventory().unwrap())
        .unwrap();
    for size in [64 * 1024 * 1024 - 1, 64 * 1024 * 1024, 64 * 1024 * 1024 + 1] {
        delta.resize(size, b' ');
        assert_eq!(phone.apply(&delta).is_ok(), size <= 64 * 1024 * 1024);
    }
    drop(phone);
    let phone = Mirror::open(&path, &id).unwrap();
    assert_eq!(phone.checkpoint().unwrap(), checkpoint);
    assert_eq!(
        search(&phone, "visible")["items"].as_array().unwrap().len(),
        1
    );
}

#[test]
#[ignore = "local mirror profiling; run one MIRROR_SIZE per process"]
fn mirror_cost() {
    use std::time::Instant;
    let count: usize = std::env::var("MIRROR_SIZE").unwrap().parse().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut mac = Library::init(dir.path().join("mac")).unwrap();
    let mut last = Value::Null;
    let mixed = std::env::var_os("MIRROR_MIXED").is_some();
    for i in 0..count {
        if mixed && i % 3 == 0 {
            mac.operate("create",json!({"kind":"note","title":format!("Resolver {i}"),"text":"Inspect the TTL before updating the cache.","client_id":"profile","request_id":i.to_string()})).unwrap();
            continue;
        }
        if mixed && i % 3 == 1 {
            mac.operate("capture",json!({"kind":"source","title":format!("Reference {i}"),"url":format!("https://example.org/{i}"),"media_kind":"web","client_id":"profile","request_id":i.to_string()})).unwrap();
            continue;
        }
        last = mac
            .operate(
                "create",
                json!({
                    "kind":"concept","title":format!("Resolver dependency {i}"),
                    "client_id":"profile","request_id":i.to_string()
                }),
            )
            .unwrap();
    }
    let mut phone = Mirror::open(&dir.path().join("mirror"), &mac.id().unwrap()).unwrap();
    let mut feed = MirrorFeed::default();
    for phase in ["bootstrap", "edit", "fallback"] {
        if phase == "edit" {
            mac.operate(
                "update",
                json!({"action":"edit","id":last["id"],"expected_version":1,
                "title":"Changed dependency","client_id":"profile","request_id":"edit"}),
            )
            .unwrap();
        } else if phase == "fallback" {
            feed = MirrorFeed::default();
        }
        let start = Instant::now();
        let checkpoint = phone.checkpoint().unwrap();
        let mut sent = checkpoint.len();
        let delta = match feed.delta(&mac, &checkpoint) {
            Ok(bytes) => bytes,
            Err(kernel::Error::NotFound(_)) if phase == "fallback" => {
                let inventory = phone.inventory().unwrap();
                sent += inventory.len();
                feed.delta(&mac, &inventory).unwrap()
            }
            result => result.unwrap(),
        };
        let prepare = start.elapsed();
        assert_eq!(phone.apply(&delta).unwrap(), MirrorUpdate::Updated);
        let elapsed = start.elapsed();
        if phase == "edit" {
            assert_eq!(
                search(&phone, "Changed dependency")["items"][0]["id"],
                last["id"]
            );
        }
        eprintln!(
            "{count} {phase}: {:?} prepare={prepare:?} request={sent} response={}",
            elapsed,
            delta.len()
        );
        assert_eq!(
            phone.query(ClientQuery::Status).unwrap().sequence,
            mac.query(ClientQuery::Status).unwrap().sequence
        );
    }
}
