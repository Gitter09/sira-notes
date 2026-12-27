use kernel::{CaptureManifest, Error};
use serde_json::json;
use sha2::{Digest, Sha256};

const TEXT: &str = include_str!("../../../fixtures/capture-v1.json");
const MEDIA: &str = include_str!("../../../fixtures/capture-media-v1.json");

#[test]
fn shared_fixtures_have_stable_canonical_digests() {
    let manifest = CaptureManifest::parse(TEXT).unwrap();
    let reordered = r#"{"metadata":{"comment":"Why is the old address still cached?"},"assets":[],"payload_version":1,"captured_at":"2026-12-27T09:30:00Z","origin_device":"01944160-0000-7000-8000-000000000002","id":"01944160-0000-7000-8000-000000000001"}"#;
    let canonical = r#"{"assets":[],"captured_at":"2026-12-27T09:30:00Z","id":"01944160-0000-7000-8000-000000000001","metadata":{"comment":"Why is the old address still cached?"},"origin_device":"01944160-0000-7000-8000-000000000002","payload_version":1}"#;
    assert_eq!(
        manifest.digest().unwrap(),
        hex::encode(Sha256::digest(canonical))
    );
    assert_eq!(
        manifest.digest().unwrap(),
        CaptureManifest::parse(reordered).unwrap().digest().unwrap()
    );

    let mut media = CaptureManifest::parse(MEDIA).unwrap();
    let original = media.digest().unwrap();
    media.metadata["comment"] = json!("A different caption");
    let caption_changed = media.digest().unwrap();
    assert_ne!(original, caption_changed);
    media.assets[0].digest = "00".repeat(32);
    assert_ne!(caption_changed, media.digest().unwrap());
}

#[test]
fn rfc8785_serializes_numbers_and_sorts_keys_by_utf16() {
    // RFC 8785 §3.2.2 numerical sample and §3.2.3 property ordering sample.
    let numbers = [
        "333333333.33333329",
        "1E30",
        "4.50",
        "2e-3",
        "0.000000000000000000000000001",
    ]
    .map(|number| number.parse::<f64>().unwrap());
    assert_eq!(
        serde_json_canonicalizer::to_string(&numbers).unwrap(),
        "[333333333.3333333,1e+30,4.5,0.002,1e-27]"
    );
    let keys = json!({"\u{20ac}":1,"\r":2,"\u{fb33}":3,"1":4,"\u{1f600}":5,"\u{80}":6,"\u{f6}":7});
    assert_eq!(
        serde_json_canonicalizer::to_string(&keys).unwrap(),
        "{\"\\r\":2,\"1\":4,\"\u{80}\":6,\"ö\":7,\"€\":1,\"😀\":5,\"דּ\":3}"
    );
}

#[test]
fn duplicate_keys_are_rejected_before_typing_even_in_nested_arrays() {
    for raw in [
        r#"{"payload_version":1,"payload_version":1}"#,
        r#"{"metadata":{"comment":"first","\u0063omment":"second"}}"#,
        r#"{"metadata":{"extra":[{"duplicate":1,"duplicate":2}]}}"#,
    ] {
        assert!(
            matches!(CaptureManifest::parse(raw), Err(Error::Json(error)) if error.to_string().contains("duplicate"))
        );
    }
}

#[test]
fn rejects_nonportable_metadata_without_altering_the_original_url() {
    let mut manifest = CaptureManifest::parse(TEXT).unwrap();
    let url = "https://Example.org/book?t=2&query=keep";
    manifest.metadata = json!({"url": url});
    let encoded = serde_json::to_string(&manifest).unwrap();
    assert_eq!(
        CaptureManifest::parse(&encoded).unwrap().metadata["url"],
        url
    );
    manifest.metadata["staged_path"] = json!("/private/path");
    assert!(manifest.digest().is_err());
    manifest.metadata = json!({"url":"https://alice:password@example.org/"});
    assert!(manifest.validate().is_err());
}

#[test]
fn accepts_a_separate_ocr_comment_linked_to_its_source() {
    let mut manifest = CaptureManifest::parse(TEXT).unwrap();
    manifest.metadata = json!({"comment": "Recognized text"});
    let unlinked_digest = manifest.digest().unwrap();
    let source = "01944160-0000-7000-8000-00000000000a";
    manifest.metadata["derived_from"] = json!(source);
    let encoded = serde_json::to_string(&manifest).unwrap();
    let parsed = CaptureManifest::parse(&encoded).unwrap();
    assert_eq!(parsed.metadata["derived_from"], source);
    assert_ne!(parsed.digest().unwrap(), unlinked_digest);
}

#[test]
fn rejects_invalid_ocr_source_ids() {
    let mut manifest = CaptureManifest::parse(TEXT).unwrap();
    for source in [
        json!(null),
        json!(42),
        json!("not a UUID"),
        json!("01944160-0000-4000-8000-00000000000a"),
        json!("01944160-0000-7000-8000-00000000000A"),
        json!(manifest.id.as_str()),
    ] {
        manifest.metadata["derived_from"] = source;
        assert!(manifest.validate().is_err(), "{}", manifest.metadata);
    }
}

#[test]
fn requires_a_nonblank_comment_for_ocr_even_with_an_asset() {
    let mut manifest = CaptureManifest::parse(MEDIA).unwrap();
    manifest.metadata = json!({"derived_from": "01944160-0000-7000-8000-00000000000a"});
    assert!(manifest.validate().is_err());
    manifest.metadata["comment"] = json!(" \t\n");
    assert!(manifest.validate().is_err());
}

#[test]
fn validates_manifest_version_positions_sizes_and_content() {
    let mut manifest = CaptureManifest::parse(MEDIA).unwrap();
    manifest.payload_version = 2;
    assert!(matches!(manifest.validate(), Err(Error::Unsupported(_))));
    manifest.payload_version = 1;
    manifest.assets[0].position = 1;
    assert!(manifest.validate().is_err());
    manifest.assets[0].position = 0;
    manifest.assets[0].size_bytes = 1 << 53;
    assert!(manifest.validate().is_err());
    manifest.assets[0].size_bytes -= 1;
    manifest.metadata = json!({"reading_context":{"title":"A book"}});
    assert!(manifest.validate().is_ok());
    manifest.assets.clear();
    assert!(manifest.validate().is_err());
    manifest.metadata["url"] = json!("https://example.org/book?a=1");
    assert!(manifest.validate().is_ok());
}

#[test]
fn validates_selector_coordinates_and_utf8_span_width() {
    let mut manifest = CaptureManifest::parse(TEXT).unwrap();
    for selector in [
        json!({"v":1,"kind":"time","start_ms":0,"end_ms":1}),
        json!({"v":1,"kind":"text","start_byte":2,"end_byte":4,"quote":"é"}),
        json!({"v":1,"kind":"pdf","page":1,"rects":[{"x":0.25,"y":0.5,"width":0.75,"height":0.5}]}),
        json!({"v":1,"kind":"image","x":0,"y":0,"width":1,"height":1}),
    ] {
        manifest.metadata["selector"] = selector;
        assert!(manifest.validate().is_ok(), "{}", manifest.metadata);
    }
    for selector in [
        json!({"v":2,"kind":"time","start_ms":0}),
        json!({"v":1,"kind":"time","start_ms":-1}),
        json!({"v":1,"kind":"time","start_ms":100,"end_ms":100}),
        json!({"v":1,"kind":"text","start_byte":2,"end_byte":3,"quote":"é"}),
        json!({"v":1,"kind":"pdf","page":0}),
        json!({"v":1,"kind":"image","x":0.5,"y":0,"width":0.75,"height":1}),
    ] {
        manifest.metadata["selector"] = selector;
        assert!(manifest.validate().is_err(), "{}", manifest.metadata);
    }
}
