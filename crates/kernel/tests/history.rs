use kernel::{
    CaptureManifest, ClientQuery, HistoryFilter, Library, Mirror, MirrorFeed, TransferStatus,
};
use serde_json::json;

fn save(phone: &mut Library) -> kernel::Result<CaptureManifest> {
    let manifest = CaptureManifest {
        payload_version: 1,
        id: uuid::Uuid::now_v7().to_string(),
        origin_device: phone.id()?,
        captured_at: "2026-01-01T00:00:00Z".into(),
        metadata: json!({"comment":"Original observation"}),
        assets: vec![],
    };
    phone.save_capture(&manifest, &[], &manifest.id)?;
    Ok(manifest)
}

#[test]
fn drain_skips_still_pending_rows_and_defers_new_captures() -> kernel::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut phone = Library::init(dir.path().join("phone"))?;
    let mut ids = Vec::new();
    for _ in 0..51 {
        ids.push(save(&mut phone)?.id);
    }
    let first = phone.pending_transfers(0, None)?;
    assert_eq!(first.ids, ids[..50]);
    let later = save(&mut phone)?;
    let second = phone.pending_transfers(first.next.unwrap(), Some(first.through))?;
    assert_eq!(second.ids, ids[50..]);
    assert_eq!(second.next, None);
    let next_run = phone.pending_transfers(first.next.unwrap(), None)?;
    assert_eq!(next_run.ids, [ids[50].clone(), later.id]);
    Ok(())
}

fn sync(mac: &Library, mirror: &mut Mirror) -> kernel::Result<()> {
    let delta = MirrorFeed::default().delta(mac, &mirror.inventory()?)?;
    mirror.apply(&delta)?;
    Ok(())
}

#[test]
fn history_seeks_newest_first_and_can_find_an_old_capture_directly() -> kernel::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut phone = Library::init(dir.path().join("phone"))?;
    let mut ids = Vec::new();
    for _ in 0..50 {
        ids.push(save(&mut phone)?.id);
    }
    assert!(
        phone
            .history_page(None, None, HistoryFilter::All, None, None)?
            .next
            .is_none()
    );
    ids.push(save(&mut phone)?.id);
    ids.reverse();

    let first = phone.history_page(None, None, HistoryFilter::All, None, None)?;
    let second = phone.history_page(
        None,
        None,
        HistoryFilter::All,
        Some(first.next.unwrap()),
        None,
    )?;
    assert_eq!(first.rows.len(), 50);
    assert_eq!(second.rows.len(), 1);
    assert!(second.next.is_none());
    assert!(
        first
            .rows
            .iter()
            .chain(&second.rows)
            .map(|row| &row.manifest.id)
            .eq(&ids)
    );

    let old = phone.history_page(None, None, HistoryFilter::Pending, None, Some(&ids[50]))?;
    assert_eq!(old.rows.len(), 1);
    assert_eq!(old.rows[0].manifest.id, ids[50]);
    assert_eq!(old.rows[0].delivery, TransferStatus::Pending);
    assert_eq!(old.rows[0].archived, None);
    let missing = uuid::Uuid::now_v7().to_string();
    assert!(
        phone
            .history_page(None, None, HistoryFilter::All, None, Some(&missing))?
            .rows
            .is_empty()
    );
    Ok(())
}

#[test]
fn history_uses_only_matching_cached_outcomes_and_keeps_archive_independent() -> kernel::Result<()>
{
    let dir = tempfile::tempdir()?;
    let mut phone = Library::init(dir.path().join("phone"))?;
    let mut mac = Library::init(dir.path().join("mac"))?;
    let destination = mac.id()?;
    let mut mirror = Mirror::open(&dir.path().join("mirror"), &destination)?;
    sync(&mac, &mut mirror)?;

    let first = save(&mut phone)?;
    let second = save(&mut phone)?;
    for manifest in [&first, &second] {
        assert!(phone.claim_transfer(&manifest.id, &destination, true)?);
        phone.record_receipt(&mac.import_capture(manifest, &[])?)?;
    }
    let history = |filter, mirror: Option<&Mirror>, id: Option<&str>| {
        phone.history_page(Some(&destination), mirror, filter, None, id)
    };
    let delivered = history(HistoryFilter::Delivered, None, Some(first.id.as_str()))?;
    assert_eq!(delivered.rows.len(), 1);
    assert_eq!(delivered.rows[0].delivery, TransferStatus::Delivered);
    assert_eq!(delivered.rows[0].archived, None);
    assert!(!delivered.rows[0].processed);
    let absent = history(HistoryFilter::All, Some(&mirror), Some(first.id.as_str()))?;
    assert_eq!(absent.rows[0].archived, None);
    assert!(
        history(HistoryFilter::Archived, Some(&mirror), None)?
            .rows
            .is_empty()
    );

    let note = mac.inbox_process(&first.id, "First explanation", "Review", None, None)?;
    assert_eq!(
        mac.inbox_process(&second.id, "More evidence", "", Some(&note), None)?,
        note
    );
    sync(&mac, &mut mirror)?;
    let processed = history(HistoryFilter::Processed, Some(&mirror), None)?;
    assert_eq!(
        mirror.reading_titles(std::slice::from_ref(&note))?[&note],
        "Review"
    );
    assert_eq!(processed.rows.len(), 2);
    assert_eq!(processed.rows[0].manifest.id, second.id);
    assert_eq!(processed.rows[1].manifest.id, first.id);
    for row in &processed.rows {
        assert_eq!(row.delivery, TransferStatus::Delivered);
        assert_eq!(row.archived, Some(false));
        assert!(row.processed);
        assert_eq!(row.note_id.as_deref(), Some(note.as_str()));
    }

    mac.inbox_archive(&first.id, true)?;
    // Withdrawal prevents refreshing; it does not erase the last snapshot.
    let cached = history(HistoryFilter::All, Some(&mirror), Some(first.id.as_str()))?;
    assert_eq!(cached.rows[0].archived, Some(false));
    assert!(cached.rows[0].processed);
    let mut other = Library::init(dir.path().join("other"))?;
    other.import_capture(&first, &[])?;
    other.inbox_archive(&first.id, true)?;
    let mut other_mirror = Mirror::open(&dir.path().join("other-mirror"), &other.id()?)?;
    sync(&other, &mut other_mirror)?;
    let unmatched = history(
        HistoryFilter::All,
        Some(&other_mirror),
        Some(first.id.as_str()),
    )?;
    assert_eq!(unmatched.rows[0].delivery, TransferStatus::Delivered);
    assert_eq!(unmatched.rows[0].archived, None);
    assert!(!unmatched.rows[0].processed);

    sync(&mac, &mut mirror)?;
    let archived = history(HistoryFilter::Archived, Some(&mirror), None)?;
    assert_eq!(archived.rows.len(), 1);
    assert_eq!(archived.rows[0].manifest.id, first.id);
    assert_eq!(archived.rows[0].archived, Some(true));
    assert!(archived.rows[0].processed);
    mac.inbox_archive(&first.id, false)?;
    sync(&mac, &mut mirror)?;
    assert!(
        history(HistoryFilter::Archived, Some(&mirror), None)?
            .rows
            .is_empty()
    );
    let restored = history(
        HistoryFilter::Processed,
        Some(&mirror),
        Some(first.id.as_str()),
    )?;
    assert_eq!(restored.rows[0].archived, Some(false));

    let incoming = |mirror: &Mirror| {
        mirror.query(ClientQuery::Connections(
            json!({"id":first.id,"direction":"in","basis":"authored"}),
        ))
    };
    assert_eq!(incoming(&mirror)?.result["items"][0]["subject"], note);
    let current = mac.query(ClientQuery::Read(json!({"id":note})))?;
    mac.operate("update", json!({"action":"trash","id":note,"expected_version":current.result["version"],"client_id":"mac","request_id":"hide-note"}))?;
    sync(&mac, &mut mirror)?;
    assert_eq!(incoming(&mirror)?.result["items"], json!([]));
    let hidden = history(HistoryFilter::Processed, Some(&mirror), None)?;
    assert!(
        mirror
            .reading_titles(std::slice::from_ref(&note))?
            .is_empty()
    );
    assert!(matches!(
        mirror.read_page(&note, None, 0),
        Err(kernel::Error::NotFound(_))
    ));
    assert_eq!(hidden.rows.len(), 2);
    assert!(
        hidden
            .rows
            .iter()
            .all(|r| r.processed && r.note_id.is_none())
    );
    assert!(hidden.refreshed_at.is_some());
    let replacement = phone.history_page(
        Some(&other.id()?),
        Some(&other_mirror),
        HistoryFilter::All,
        None,
        None,
    )?;
    assert!(
        replacement
            .rows
            .iter()
            .all(|r| r.archived.is_none() && !r.processed)
    );
    Ok(())
}
