mod common;

use common::{failure, invoke, reply, request, success};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Output};

const PHOTO: &[u8] = include_bytes!("../../../fixtures/media/photo.png");
const AUDIO: &[u8] = include_bytes!("../../../fixtures/media/audio.wav");
const TITLE: &str = "Résolution DNS";
const BODY: &str = "L’ancienne adresse reste en cache 🧭.";
const URL: &str = "https://example.org/dns";

fn op(library: &Path, name: &str, input: Value) -> Value {
    success(request(library, name, input))
}

fn export(library: &Path, destination: &Path, format: &str) {
    success(invoke(
        library,
        &[
            "export",
            "--dest",
            destination.to_str().unwrap(),
            "--format",
            format,
        ],
        b"",
    ));
}

fn import(library: &Path, source: &Path) -> Output {
    invoke(
        library,
        &["import", "--source", source.to_str().unwrap()],
        b"",
    )
}

fn manifest(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path.join("manifest.json")).unwrap()).unwrap()
}

fn save_media(library: &Path) -> Value {
    let photo = library.join("staging/photo.png");
    let audio = library.join("staging/audio.wav");
    fs::write(&photo, PHOTO).unwrap();
    fs::write(&audio, AUDIO).unwrap();
    let capture: Value =
        serde_json::from_str(include_str!("../../../fixtures/capture-media-v1.json")).unwrap();
    op(
        library,
        "capture",
        json!({
            "manifest":capture, "staged_files":[photo,audio], "request_id":"originals"
        }),
    );
    capture
}

fn markdown(path: &Path) -> String {
    let mut text = String::new();
    for entry in fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            text.push_str(&markdown(&path));
        } else if path.extension().is_some_and(|ext| ext == "md") {
            text.push_str(&fs::read_to_string(path).unwrap());
        }
    }
    text
}

#[test]
fn cli_restores_exact_records_original_media_and_both_conversation_branches() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("active");
    let bundle = temp.path().join("bundle");
    let restored = temp.path().join("restored");
    let identity = success(invoke(&library, &["init"], b""));
    let media = save_media(&library);
    let note = op(
        &library,
        "create",
        json!({
            "client_id":"cli", "request_id":"note", "kind":"note", "title":TITLE, "text":BODY
        }),
    );
    let selector = json!({"v":1, "kind":"time", "start_ms":1122000});
    let excerpt = op(
        &library,
        "capture",
        json!({
            "client_id":"cli", "request_id":"clip", "kind":"source", "media_kind":"video",
            "url":URL, "title":"DNS video", "selector":selector, "comment":"Pourquoi ?"
        }),
    );
    op(
        &library,
        "update",
        json!({
            "client_id":"cli", "request_id":"revise-video", "action":"revise_source",
            "id":excerpt["source_id"], "expected_version":1, "title":"DNS video (updated)"
        }),
    );
    let branch = |entry, text| {
        json!({
            "client_id":"agent", "request_id":entry, "actor_kind":"integration", "kind":"conversation",
            "host":"omp", "profile":"synthetic", "session_id":"dns",
            "messages":[
                {"entry_id":"question", "role":"user", "text":"Pourquoi le cache ?", "gap":false},
                {"entry_id":entry, "parent_key":"question", "role":"assistant", "text":text, "gap":false}
            ]
        })
    };
    let left = op(
        &library,
        "capture",
        branch("left", "Le résolveur garde le TTL."),
    );
    let right_request = branch("right", "Vérifier aussi le cache local.");
    let right = op(&library, "capture", right_request.clone());
    assert_eq!(left["id"], right["id"]);
    assert_eq!(left["message_ids"][0], right["message_ids"][0]);
    assert_ne!(left["message_ids"][1], right["message_ids"][1]);
    let edge = op(
        &library,
        "relate",
        json!({
            "client_id":"cli", "request_id":"link", "subject":left["message_ids"][1],
            "predicate":"explains", "target":excerpt["excerpt_id"],
            "qualifiers":{"topic":"résolution", "scopes":["local", "réseau"]},
            "evidence":[{"revision_id":excerpt["source_revision"], "stance":"contextualizes", "excerpt_id":excerpt["excerpt_id"]}]
        }),
    );
    op(
        &library,
        "update",
        json!({
            "client_id":"cli", "request_id":"retire", "action":"retire", "id":edge["id"],
            "expected_version":edge["version"]
        }),
    );

    export(&library, &bundle, "jsonl");
    let restored_identity = success(import(&restored, &bundle));
    assert_eq!(restored_identity["id"], identity["id"]);
    let again = temp.path().join("again");
    export(&restored, &again, "jsonl");
    let published = manifest(&bundle);
    assert_eq!(manifest(&again), published);
    let files = published["files"].as_object().unwrap();
    for required in [
        "revisions.jsonl",
        "relations.jsonl",
        "evidence.jsonl",
        "messages.jsonl",
        "capture_assets.jsonl",
    ] {
        assert!(files.contains_key(required), "missing {required}");
    }
    for name in files.keys() {
        assert_eq!(
            fs::read(bundle.join(name)).unwrap(),
            fs::read(again.join(name)).unwrap(),
            "different file: {name}"
        );
    }
    for (asset, original) in media["assets"]
        .as_array()
        .unwrap()
        .iter()
        .zip([PHOTO, AUDIO])
    {
        let path = Path::new("assets").join(asset["digest"].as_str().unwrap());
        assert_eq!(fs::read(bundle.join(&path)).unwrap(), original);
        assert_eq!(fs::read(restored.join(&path)).unwrap(), original);
    }
    let restored_capture = op(&restored, "read", json!({"id":media["id"]}));
    assert_eq!(restored_capture, media);
    let restored_note = op(&restored, "read", json!({"id":note["id"]}));
    assert_eq!(restored_note["title"], TITLE);
    assert_eq!(restored_note["blocks"][0]["content"], BODY);
    let matches = op(&restored, "search", json!({"text":"ancienne adresse"}));
    assert!(
        matches["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == note["block_id"] || item["id"] == note["id"])
    );
    let anchored = op(&restored, "read", json!({"id":excerpt["excerpt_id"]}));
    assert_eq!(anchored["selector"], selector);
    assert_eq!(anchored["target_revision"], excerpt["source_revision"]);
    assert_eq!(anchored["stale"], true);
    let conv = op(&restored, "read", json!({"id":left["id"]}));
    let messages = conv["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    for (branch, text) in [
        (&left, "Le résolveur garde le TTL."),
        (&right, "Vérifier aussi le cache local."),
    ] {
        let message = messages
            .iter()
            .find(|m| m["id"] == branch["message_ids"][1])
            .unwrap();
        assert_eq!(message["content"], text);
        assert_eq!(message["ancestor_id"], branch["message_ids"][0]);
    }
    assert_eq!(op(&restored, "capture", right_request), right);
    let active = op(
        &restored,
        "connections",
        json!({"id":left["message_ids"][1], "basis":"authored"}),
    );
    assert_eq!(active["items"], json!([]));
    let retained = fs::read_to_string(again.join("relations.jsonl")).unwrap();
    let retired = retained
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .find(|row| row["id"] == edge["id"])
        .unwrap();
    assert!(retired["retired_sequence"].is_string());
    let evidence = fs::read_to_string(again.join("evidence.jsonl")).unwrap();
    assert!(
        evidence
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .any(|row| {
                row["relation_id"] == edge["id"]
                    && row["revision_id"] == excerpt["source_revision"]
                    && row["excerpt_id"] == excerpt["excerpt_id"]
                    && row["stance"] == "contextualizes"
            })
    );

    let readable = temp.path().join("readable");
    export(&library, &readable, "markdown");
    let prose = markdown(&readable);
    for expected in [TITLE, BODY, URL, note["id"].as_str().unwrap()] {
        assert!(prose.contains(expected), "Markdown missing {expected:?}");
    }
}

#[test]
fn unsafe_interchange_never_publishes_or_overwrites_a_library() {
    let temp = tempfile::tempdir().unwrap();
    let library = temp.path().join("active");
    success(invoke(&library, &["init"], b""));
    let capture = save_media(&library);
    let photo = Path::new("assets").join(capture["assets"][0]["digest"].as_str().unwrap());
    let previous = temp.path().join("previous");
    success(invoke(&previous, &["init"], b""));
    let sentinel = op(
        &previous,
        "create",
        json!({
            "client_id":"cli", "request_id":"keep", "kind":"note", "text":"Do not replace this library"
        }),
    );
    let previous_state = op(&previous, "read", json!({"id":sentinel["id"]}));
    let attacker = temp.path().join("outside");
    fs::write(&attacker, PHOTO).unwrap();
    let bundle = temp.path().join("bundle");
    export(&library, &bundle, "jsonl");
    assert!(!import(&previous, &bundle).status.success());
    assert_eq!(
        op(&previous, "read", json!({"id":sentinel["id"]})),
        previous_state
    );

    let manifest_path = bundle.join("manifest.json");
    let original = manifest(&bundle);
    let asset_path = bundle.join(&photo);
    let destination = temp.path().join("unpublished");
    let reject = |name: &str, code: Option<&str>| {
        let output = import(&destination, &bundle);
        assert!(!output.status.success(), "accepted {name}");
        if let Some(code) = code {
            failure(output, code);
        } else {
            assert_eq!(reply(&output)["ok"], false, "{name}");
        }
        assert!(!destination.exists(), "published {name}");
        assert_eq!(
            op(&previous, "read", json!({"id":sentinel["id"]})),
            previous_state
        );
        assert_eq!(fs::read(&attacker).unwrap(), PHOTO);
    };

    let mut newer = original.clone();
    newer["format_version"] = json!(999);
    fs::write(&manifest_path, serde_json::to_vec(&newer).unwrap()).unwrap();
    reject("newer format", Some("unsupported_version"));

    for name in ["../outside", attacker.to_str().unwrap()] {
        let mut traversal = original.clone();
        let descriptor = traversal["files"][photo.to_str().unwrap()].clone();
        traversal["files"][name] = descriptor;
        fs::write(&manifest_path, serde_json::to_vec(&traversal).unwrap()).unwrap();
        reject(name, None);
    }
    fs::write(&manifest_path, serde_json::to_vec(&original).unwrap()).unwrap();

    let mut damaged = PHOTO.to_vec();
    damaged[0] ^= 1;
    fs::write(&asset_path, damaged).unwrap();
    reject("same-size corrupt asset", None);

    #[cfg(unix)]
    {
        fs::remove_file(&asset_path).unwrap();
        std::os::unix::fs::symlink(&attacker, &asset_path).unwrap();
        reject("symlink with matching asset bytes", None);
    }
}
