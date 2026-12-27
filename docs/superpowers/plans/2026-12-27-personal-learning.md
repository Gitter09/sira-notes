# Sira kernel implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Save a photo of a Kindle passage and a spoken observation offline on Android, recover both after restart, and deliver them exactly once to a paired Mac inbox. Then make that material usable in notes, diagrams and selected agent discussions.

**Architecture:** Android and macOS each own a private SQLite database and immutable local assets. One Rust library enforces the capture, identity, receipt and retrieval contracts. Kotlin owns Android interactions and scheduling; a separate Mac process accepts authenticated deliveries. No live database sharing, camera implementation, required VPS, cloud account or model.

**Tech Stack:** Rust 2024, rusqlite (bundled SQLite, FTS5, backup), serde, UUIDv7, SHA-256, UniFFI, Kotlin, Compose, Android NDK, WorkManager, macOS CLI, TLS, TypeScript host adapters and MCP stdio.

---

Source of requirements: [Draft 2](../specs/2026-12-26-knowledge-kernel-design.md). All implementation paths below are proposed, relative to the repository root. The workspace currently contains documentation only. Commands are future execution gates, not completed checks. The first three milestones form one usable release; do not start with a graph editor, MCP server or sync service.

## Delivery rules and ownership

- Kernel owner: `crates/kernel/`, schema, wire fixtures and migrations. Only this layer writes the library. Mobile owner: `crates/android/`, `android/`, native build script. Desktop owner: `crates/cli/`, `crates/receiver/`. Integration owner: `adapters/`, protocol compatibility tests and release evidence. One owner edits workspace membership and lockfiles.
- Land the capture contract first. After task 3, mobile bindings and desktop inbox can progress independently. After task 5, Android interaction and transport work can use the same local fixtures. Join only at task 11. Later milestones consume stable IDs, not each other's UI implementations.
- For each task: add its failing case, run the named target and confirm the intended failure, make the smallest change, repeat the target, then review the diff. A missing toolchain is not a valid failing test. Use temporary libraries and synthetic photos/audio only. Make focused local commits in a user-approved Git repository; never initialize or publish a remote implicitly.
- Rust integration tests below live in `crates/<package>/tests/<target>.rs`; package names are `kernel`, `android-bridge`, `receiver` and `knowledge` for directories `kernel`, `android`, `receiver` and `cli`. Android source paths below are relative to `android/app/src/main/java/local/learning/`; device tests use `android/app/src/androidTest/java/local/learning/`. Run Android commands from `android/` unless otherwise indicated.

## M1 — Durable capture, before networking

### Task 1 · Prove the native build and storage boundary

- [ ] Record `rustc -Vv`, `cargo -V`, `java -version`, `adb devices -l` and installed SDK/NDK versions. Choose a stable Rust release supporting edition 2024; pin the tested Rust, JDK, SDK, NDK, Kotlin and Gradle versions in `rust-toolchain.toml`, `android/gradle/libs.versions.toml`, `android/app/build.gradle.kts` and the Gradle wrapper. Keep machine-specific SDK paths out of source control. Use one physical Android device before claiming release readiness.
- [ ] Create root `Cargo.toml` (resolver 3), `Cargo.lock`, `crates/kernel/Cargo.toml`, `crates/kernel/src/lib.rs`, `crates/kernel/src/store.rs` and `crates/kernel/migrations/0001_library.sql`. Start with `kernel` only; add other members when their first working operation lands. Keep `clap`, network and Android dependencies out of `kernel`.
- [ ] In `crates/kernel/tests/library.rs`, assert opening a missing directory fails without creating it, initialization persists a UUID through reopen, a second init refuses overwrite, and opening a future schema leaves it untouched. Verify foreign keys on two connections and FTS5 via a temporary virtual table. Run `cargo test -p kernel --test library`.
- [ ] Implement `Library::init(path)` and `Library::open(path)` returning `Result<Library, Error>`. Set foreign keys, WAL, full synchronous durability and bounded busy timeout. Install the singleton library row and schema version transactionally. The Android app explicitly calls init on first use only; existing corrupt stores must never trigger reinitialization. Repeat the test; expect all cases green.

### Task 2 · Freeze the portable manifest

- [ ] Create `crates/kernel/src/capture.rs`, `fixtures/capture-v1.json` and `crates/kernel/tests/manifest.rs`. Keep a tiny text fixture independent of timestamps generated at runtime. The wire shape is:

```json
{
  "payload_version": 1,
  "id": "01944160-0000-7000-8000-000000000001",
  "origin_device": "01944160-0000-7000-8000-000000000002",
  "captured_at": "2026-12-27T09:30:00Z",
  "metadata": {"comment": "Why is the old address still cached?"},
  "assets": []
}
```

- [ ] `metadata` permits optional comment, original URL, Draft 2 selector and reading context (title, chapter, location). Each ordered asset has `position`, `role`, `media_type`, `size_bytes` and lowercase SHA-256 `digest`. Position starts at zero. Storage paths, delivery state, credentials and the digest of the manifest itself are never serialized into it. Require content, not a title. A reading context alone is not content.
- [ ] Add `fixtures/capture-media-v1.json` with generated synthetic PNG and audio under `fixtures/media/`; use actual byte counts and hashes. Check RFC 8785 canonicalization against published vectors, then digest the canonical UTF-8 bytes with SHA-256. Reject duplicate keys, unknown versions, noncontiguous positions, malformed selectors and sizes outside the exact JSON integer range. Object-key reordering preserves the digest; changing an attachment or caption changes it. Run `cargo test -p kernel --test manifest` before and after implementing `CaptureManifest::validate()` and `CaptureManifest::digest()`.

### Task 3 · Save and recover an immutable capture

- [ ] Add `crates/kernel/migrations/0002_capture.sql`, `crates/kernel/src/assets.rs`, `crates/kernel/src/outbox.rs` and `crates/kernel/tests/capture.rs`. Implement the Draft 2 subset: objects, actors, revisions, captures, assets, ordered capture assets, requests, changes, receiver receipts and local outbox. The capture ID is the object ID. Use explicit foreign keys, unique request keys and unique receipt `(origin_device,capture_id)`; never replace a conflicting row.
- [ ] Test `save_capture(manifest, staged_files, request_id)` against a disposable library. Save one image and recording; reopen, compare byte hashes and assert exactly one inbox root. Repeat a request after a lost result, then reuse its ID with changed content. Expect the original result followed by a conflict. Run `cargo test -p kernel --test capture`.
- [ ] Stream input into private temporary files on the asset filesystem; verify length and digest, sync, atomically install by digest and sync the directory where supported. Under `BEGIN IMMEDIATE`, check the retry receipt, insert all references, change record, outbox and result, then commit. Do not hold the write transaction during copying. A local save never requires a pairing: allow an unassigned pending destination until the user selects a Mac. Receiver imports never enqueue outbound copies.
- [ ] Simulate failure before file installation, after installation but before commit, and after commit but before scheduling. Expect no partial inbox item, no dangling asset reference and one recoverable pending entry respectively. Same bytes under two captures share physical storage, not identities. Repeat the target.

### Task 4 · Mac inbox, migrations and backup

- [ ] Create `crates/cli/Cargo.toml`, `crates/cli/src/main.rs`, `crates/kernel/src/backup.rs`, `crates/cli/tests/inbox.rs` and `crates/kernel/tests/recovery.rs`. Provide `knowledge --library DIR init`, `capture --json`, `inbox --json`, `read --json`, `backup DEST` and `restore SNAPSHOT` into a fresh directory. Use stdin for payloads, stdout for results, stderr for diagnostics. List pending review items by commit sequence; return original locator and asset roles. Filing is a version-checked update, not deletion.
- [ ] Use SQLite online backup plus a pinned set of immutable referenced files. Verify hashes, foreign keys and integrity before atomically publishing. Exclude pairing credentials and invalidate live transport state on restoration. Test interrupted migration, newer schema, corrupt asset, disk-full simulation, Unicode paths and backup during a concurrent save. A snapshot must contain either the complete old state or complete new state. Never migrate the only copy without a verified backup.
- [ ] Run `cargo test -p knowledge --test inbox` and `cargo test -p kernel --test recovery`. Compare original/restored IDs, metadata, receipts and file bytes. Rollback: close writers, restore into a sibling directory using the last compatible binary, verify, then switch the configured library. Preserve the failed directory for diagnosis.

### Task 5 · Rust to Kotlin bridge

- [ ] Add `crates/android/Cargo.toml`, `crates/android/src/lib.rs`, `crates/android/src/bin/uniffi-bindgen.rs`, `scripts/build-android.sh`, `android/settings.gradle.kts`, `android/build.gradle.kts`, `android/app/build.gradle.kts` and `android/app/src/main/AndroidManifest.xml`. Use UniFFI proc macros and the same pinned generator/runtime version. Build the generator on the host, not the target. Expose an opaque library handle, typed errors, `saveCapture`, `listInbox`, `readCapture`, `pendingTransfers` and `recordReceipt`; pass private staged paths or handles, not giant byte arrays. Restrict paths to app-owned staging and reject symlinks.
- [ ] Install Rust targets using `rustup target add aarch64-linux-android x86_64-linux-android`. Have the script build the host binding metadata, generate Kotlin into the Gradle build directory and build both JNI ABIs via cargo-ndk. Wire generated sources, native libraries and Android JNA runtime to Gradle. No checked-in generated binaries.
- [ ] In `BridgeTest.kt` save the shared fixture, dispose the handle, reopen, and match Rust's ID and digest. Reject a path outside staging. Run `./scripts/build-android.sh` at root, then `./gradlew :app:assembleDebug :app:connectedDebugAndroidTest` on emulator and arm64 hardware. Gate: no missing symbols or second SQLite implementation; Rust and Kotlin read identical bytes.

## M2 — Android offline capture

### Task 6 · Import from the regular camera roll

- [ ] Create `MainActivity.kt`, `CaptureScreen.kt`, `CaptureViewModel.kt`, `ImportFile.kt` and `ImportTest.kt`; update the manifest. Provide quick text, **Import photo**, **Record audio**, optional context, Save and a local Inbox. Use the system file picker, not a camera or custom gallery. The app must not declare `CAMERA`, `READ_MEDIA_IMAGES` or broad storage access.

```kotlin
val pickPhoto = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
    if (uri != null) viewModel.importPhoto(uri)
}
Button(onClick = { pickPhoto.launch(arrayOf("image/*")) }) { Text("Import photo") }
```

- [ ] `CaptureViewModel.importPhoto(Uri)` opens a `ContentResolver` stream on `Dispatchers.IO`, checks actual decodability and bounded size, and copies bytes without recompression to private draft storage. Do not resolve filesystem paths from URIs or defer reading to sync. Reject empty, inaccessible or oversized files visibly. A canceled picker leaves prior draft content intact. Use an app-private draft directory plus atomically replaced draft metadata; recover only completely installed parts.
- [ ] Add `ACTION_SEND` support for text, URLs, photos and audio. Treat MIME, names and lengths as untrusted hints. Preview before Save. Deduplicate intent handling across activity recreation, not deliberate repeated shares. Exercise airplane mode, expired grants, interrupted copies, full disk, rotation and a photo deleted from the gallery after import. Run `./gradlew :app:connectedDebugAndroidTest -Pandroid.testInstrumentationRunnerArguments.class=local.learning.ImportTest`. The private copy must open after restart.

### Task 7 · Combine media, reading context and local review

- [ ] Create `VoiceRecorder.kt`, `DraftStore.kt`, `InboxScreen.kt`, `ReadingContext.kt` and `DraftTest.kt`. Request microphone permission only on record. Finalize audio before attaching it; denial or interruption must not discard the image. Persist completed parts promptly. Allow text-only, photo-only, audio-only and mixed captures. Suggest a recently confirmed book and chapter, never silently assign them.
- [ ] Save with a stable request ID across double taps and process recreation. Display **Saved on phone** only after Rust commits. Drop the draft only after confirming its receipt. A failed save retains a recoverable draft. Offer optional bundled on-device OCR in `PhotoText.kt` after local save; show editable results separately and persist accepted text as a linked addition. No network model download, destructive replacement or OCR dependency on the save path.
- [ ] Run `./gradlew :app:connectedDebugAndroidTest -Pandroid.testInstrumentationRunnerArguments.class=local.learning.DraftTest`. On a physical phone, import a synthetic book photo, add ten seconds of audio, save offline, force-stop, reboot and reopen both. Test denied microphone, OCR failure and process death between commit and queue scheduling. Measure ten simple local URL saves from share-target selection to confirmation; record device, OS and individual timings against the five-second target. Do not count typing time or report emulator timing as hardware evidence.

## M3 — Paired Android → Mac delivery

### Task 8 · Pair devices without granting library access

- [ ] Add `crates/receiver/Cargo.toml`, `crates/receiver/src/pairing.rs`, `crates/receiver/src/lib.rs`, `crates/cli/src/receive.rs`, `PairDevice.kt` and `crates/receiver/tests/pairing.rs`. `knowledge receive --pair` starts an opt-in receiver and displays a single-use, short-lived enrollment QR with endpoint, library ID, TLS pin and token. Offer a copyable enrollment string for use without a scanner. Accept pasted details or an external system QR scanner; no in-app camera dependency. Never log enrollment strings.
- [ ] Generate the phone key in Android Keystore. Pin Mac TLS before enrollment, require explicit Mac confirmation, bind the issued client identity to the origin device and destination library, and require mutual TLS afterward. Use platform TLS on Android and a maintained Mac TLS stack with Keychain-backed secrets. Store no private keys in exports. Separate enrollment from capture routes; no general read or filesystem route.
- [ ] Run `cargo test -p receiver --test pairing`. Reject expired/replayed tokens, mismatched pins, wrong libraries, revoked devices and authenticated devices claiming another origin. Verify a successful pairing can be revoked without deleting pending captures. Use test-only credentials and a temporary keychain for integration checks.

### Task 9 · Idempotent receiver

- [ ] Add `crates/receiver/src/delivery.rs`, `crates/kernel/src/receipt.rs`, `crates/receiver/tests/delivery.rs` and `fixtures/receipt-v1.json`. Restrict the v1 HTTPS API to pairing, manifest offer, missing asset upload and commit. `POST /v1/offers` accepts the task 2 manifest, returning an existing receipt or a scoped offer ID and missing digests. `PUT /v1/offers/{id}/assets/{digest}` accepts only that offer's declared bytes. `POST /v1/offers/{id}/commit` returns the durable receipt. Scope offers to the authenticated device, expire staging and never expose arbitrary digest lookups.
- [ ] Set explicit initial receiver limits: 64 KiB manifest, 16 assets, 256 MiB per asset and 512 MiB total per offer. Reject excess before writing and enforce streamed limits even without Content-Length. Show a permanent actionable error, keep the phone original. Check storage and fail closed on hash mismatch. Re-offer after interruption; restart only missing files. Never trust network-supplied paths.
- [ ] Reuse the task 3 transaction with receipt key `(origin_device,capture_id)`. Receipt fields: destination library, origin device, capture ID, manifest digest and committed sequence. Reply only after commit. Same key and different digest conflicts. Run `cargo test -p receiver --test delivery` for out-of-order upload, missing bytes, size boundaries, simultaneous retries, lost response after commit and replay after filing. Expect one inbox identity and no reappearance of a filed item.

### Task 10 · Android scheduling and status

- [ ] Create `TransferWorker.kt`, `ReceiverDiscovery.kt`, `TransferClient.kt`, `TransferTest.kt`; add WorkManager and network permissions. Discover via NSD/Bonjour with manual address fallback. Request platform local-network permission where required. Discovery never replaces certificate verification. Try the enrolled receiver on a usable LAN even without public internet; provide foreground **Sync now** when background scheduling or network validation delays work.
- [ ] Use unique work per destination, not per UI event. Claim queued captures transactionally, recover abandoned sends on restart and rescan pending entries on launch. Show `Unpaired`, `Pending`, `Sending`, `Needs attention` or `Delivered to Mac`. Retry temporary network errors with bounded exponential backoff. Do not repeatedly retry revoked credentials, rejected content or storage exhaustion. Only a matching authenticated receipt moves a capture to delivered. Keep originals and warn before deleting pending items.
- [ ] Run `./gradlew :app:connectedDebugAndroidTest -Pandroid.testInstrumentationRunnerArguments.class=local.learning.TransferTest`. Kill during upload and after Mac commit. Verify resume, duplicate suppression, wrong-receipt rejection, manual retry and durable pending status when the Mac sleeps.

### Task 11 · First personal release checkpoint

- [ ] Build with `cargo build --release -p knowledge`, `./scripts/build-android.sh` and `(cd android && ./gradlew :app:assembleDebug :app:lintDebug)`. Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `(cd android && ./gradlew :app:connectedDebugAndroidTest)` at the integration gate. Require zero failed tests and confirm device tests actually ran.
- [ ] Use an empty disposable directory on the Mac. In one terminal:

```sh
LIB=$(mktemp -d)/library
BIN=target/release/knowledge
"$BIN" --library "$LIB" init
"$BIN" --library "$LIB" receive --pair
```

- [ ] On the phone, save the mixed capture offline before pairing. Remove the test image from the source gallery; reboot the phone. Pair and assign the pending capture to this library. Interrupt transfer, retry, then stop the receiver and run `"$BIN" --library "$LIB" inbox --json` in the same shell. Expect one item with both roles; compare transferred hashes against the phone manifest and open both files. Repeat with peer isolation enabled and then a reachable hotspot. No live personal data until this passes.
- [ ] Record evidence in `docs/verification/android-mac.md`: device and OS versions, build revision, duration, hashes, retry count, final inbox count and restore result. Stop before expanding scope if anything is missing. Roll back by disabling the receiver and reverting to the last compatible build; never uninstall or clear app data with unsent captures. Direct delivery is the default. Only plan an encrypted self-hosted relay if real pairing/availability evidence warrants it; relay storage must never stand in for Mac acknowledgment.

## M4 — Turn captures into connected knowledge

### Task 12 · Notes, references, revisions and interchange

- [ ] Extend `crates/kernel/migrations/0003_knowledge.sql`, `crates/kernel/src/document.rs`, `crates/kernel/src/anchor.rs`, `crates/kernel/src/relation.rs` and `crates/kernel/tests/knowledge.rs`. Build ordered blocks, immutable note snapshots, sources, excerpts and typed relations from Draft 2 §§3–5. Promote one capture into multiple excerpts without deleting the original. On moves validate both parents, update snapshots atomically and preserve block IDs. Reject structural cycles. Test pinned versus live citations, Unicode boundaries, video time, image rectangles and one-based PDF pages.
- [ ] Keep authored edges separate from computed backlinks and structure. Normalize symmetric endpoints, validity intervals and canonical qualifiers. Enforce unique active edges; preserve evidence and retire rather than rewrite. Test proposed versus accepted links and atomic correction. Run `cargo test -p kernel --test knowledge` including two writers editing the same version: exactly one advances it.
- [ ] Implement `crates/kernel/src/interchange.rs`, `crates/cli/src/export.rs` and `crates/cli/tests/roundtrip.rs` per §7. Emit deterministic versioned JSONL, original assets and readable Markdown separately. Restore only into staging. Run `cargo test -p knowledge --test roundtrip` for record and hash equality, unsupported versions, malicious paths, symlinks, damaged assets and no modification to the existing library. Extend this fixture with every later record kind.

### Task 13 · Selective conversations, CLI and MCP

- [ ] Create `crates/kernel/src/conversation.rs`, `crates/cli/src/mcp.rs`, `adapters/shared/selection.ts`, `adapters/omp/index.ts` and `adapters/pi/index.ts`. Use `fixtures/session-branches.json` containing a shared question, two branches, a tool response, hidden metadata, a missing parent and a cycle. Resolve only a selected root-to-leaf path, preview visible text with redaction and cancellation, and namespace IDs by host/profile/session/entry. Never import whole histories implicitly. Preserve gap flags and partial-selection identities.
- [ ] Add `adapters/selection.test.ts`, `crates/cli/tests/agents.rs` and `adapters/package.json` with a pinned TypeScript test runner and lockfile. Run `npm --prefix adapters ci && npm --prefix adapters test` and `cargo test -p knowledge --test agents`. Verify canceled previews write nothing, siblings never leak, multiple captures reuse common entries and changed text conflicts. Scan synthetic exports for the fixture's forbidden sentinel. Use manual approved text for unsupported hosts; never assume MCP exposes the active conversation.
- [ ] Expose §6 JSON operations through the same Rust dispatcher. Start MCP read-only with structured schemas and local-only administrative commands. Test a real stdio initialize/list/call cycle, forbidden mutation, stale version and no raw SQL or path selection. Verify OMP capture followed by Pi lookup using a disposable session. No automatic hooks.

## M5 — Recall and identity

### Task 14 · Search and explain the result

- [ ] Add `crates/kernel/migrations/0004_recall.sql`, `crates/kernel/src/search.rs`, `crates/kernel/src/traverse.rs`, `crates/kernel/src/identity.rs` and `crates/kernel/tests/recall.rs`. Implement shared field definitions, memberships, typed values, exact origin lookup, ambiguous aliases and reviewed redirects. Before merge show collisions; undo only when affected versions still match. Keep evidence and original author distinct from reviewer.
- [ ] Implement transactional FTS5 and bounded breadth-first traversal using Draft 2 §6 limits, incoming/outgoing paths, revision-aware evidence and sequence-bound cursors. `cargo test -p kernel --test recall` must resolve the “old address” fixture to 1,122 seconds, the approved exchange and personal note. Test parallel edges, cycles, filtering before counts, stale cursor failure, trash/restore, alias collisions and identical ordered results after reindex. Repeat the round-trip gate including redirects and historical evidence.

## M6 — Visual exploration and browser capture

### Task 15 · Separate representations from identity

- [ ] Create `crates/kernel/migrations/0005_views.sql`, `crates/kernel/src/views.rs` and `crates/kernel/tests/views.rs`. Persist board-local geometry and lines separately from assertions. Run `cargo test -p kernel --test views`: two placements of one note reflect one edit; removing either preserves citations; promoting a visual edge requires confirmation. Include views in interchange.
- [ ] Add `adapters/browser/manifest.json`, `adapters/browser/capture.ts` and `adapters/browser/capture.test.ts`. Capture only the explicitly selected URL/text through a user action and local native messaging host, never browsing history. Reuse the same preview and capture envelope. Run the adapter suite and verify a canceled selection creates no item.
- [ ] At the desktop UI design checkpoint, compare candidate shells on native text editing, accessibility, distribution and Rust integration. Record the selected shell and concrete screen contracts in `docs/desktop-design.md` before UI work. Target `desktop/` as a thin client. Gate on manually editing a note, drawing a linked diagram, moving a placement, undoing a removal and reopening the board offline. Do not select a frontend framework by implication from the Android stack.

## M7 — Assisted learning, conditional on observed gaps

### Task 16 · Measure before adding model dependencies

- [ ] Collect a consented, de-identified query set in `fixtures/recall-cases.json` with expected IDs and failure reasons. Add `crates/kernel/tests/recall_quality.rs`; run `cargo test -p kernel --test recall_quality -- --nocapture` to report top-five hit rate and missing items. Preserve this baseline before trying semantic ranking.
- [ ] If vocabulary mismatch is demonstrated, compare optional rebuildable embeddings on the same cases. Reject regressions in exact-name retrieval, attribution or offline operation. Never store inferred links as accepted facts. Require a separate provider/privacy review before sending any content externally.
- [ ] Native discussions and recall exercises reuse the task 13 conversation import contract. Validate switching providers without losing a thread, citing an exact source revision and preserving the user's answer separately from agent feedback. Disable all models and delete generated indexes; original content, search, relationships and export must still work. These are later product gates, not prerequisites for the capture release.

## Review stops

1. **After M1:** inspect the portable fixture, storage integrity and recovery evidence before allowing real data.
2. **After M3:** try the phone-to-Mac workflow personally. Decide whether direct transfer is sufficient before spending effort on hosting.
3. **After M5:** use real recall failures to choose between investing in visual exploration, native conversations or improved retrieval. Preserve user ownership and explicit capture regardless of order.
