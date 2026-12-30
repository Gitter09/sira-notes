# Android companion implementation plan

> For implementation: use `executing-plans` with review at each gate. Check boxes record completed work, not design approval.

**Goal:** Photograph a passage offline, correct its extraction, develop a note on Mac, then find the explanation and original on Android without a network.

**Architecture:** Android owns phone captures. Mac owns editable knowledge. Rust owns both stores, revisions, provenance, validation, receipt replay, projection and authorization. Compose renders typed state; Kotlin schedules work and handles platform I/O. Swift owns workspace interaction and consent UI. Neither UI opens SQLite.

**Stack:** Existing Kotlin/Compose app, coroutines, WorkManager, Rust/UniFFI and native Swift client. Keep one Android app module. No second database, global app ViewModel, new DI framework or generic repository layer.

## Release boundary

V1 is Capture + Library, with Inbox as permanent phone history. Save only to Inbox. No phone edits to Mac objects, automatic uploads to a new destination, implicit read grants or cloud dependency. The approved browser study is a visual reference, not a client or evidence of hardware behavior. Use the [design guide](../../design-guide.md) and [evidence ledger](../../../openwiki/project/status-and-evidence.md).

```text
Phone originals + outbox  -- authenticated offer -->  Mac Inbox + receipt
Phone delivery state      <-- matching receipt ---  Mac Inbox
Phone read-only snapshot  <-- explicit read grant -  Mac library + review outcomes
Phone verified cache      <-- requested digest ----  Mac originals
```

One receipt proves delivery, never processing. No grant means no new library or review data. Existing offline copies cannot be remotely erased. Forgetting or replacing the pairing removes that mirror and cache, never local originals. Keep reading position, recents and navigation local and scoped to the pairing; clear them on replacement.

**Execution:** `K/` means `android/app/src/main/java/app/sira/android/`; `T/` means `android/app/src/androidTest/java/app/sira/android/`. New files are marked **new**. Use one reviewable change per numbered task. Start with the specified consumer failure, implement the smallest fix, run its checks below and document the observed result. Update owning OpenWiki pages and changelog with behavior changes. No release on a failed data-integrity gate.

## 0. Establish trustworthy delivery and reads — complete

- [x] **0.1 Separate outcomes.** Manual sync reports delivery and refresh independently. Background delivery remains upload-only. Inbox reads bounded status pages.
- [x] **0.2 Protect the last readable snapshot.** Preserve offline data across upgrade and interrupted replacement. Report cleanup separately from a failed refresh.
- [x] **0.2.1 Scale bootstrap.** Index mirror references and group aliases instead of repeatedly scanning the library.
- [x] **0.2.2 Scale incremental reads.** Use the change sequence for document edits and retain a verified fallback for lost checkpoints. See [host measurements and limits](../../../openwiki/project/status-and-evidence.md#offline-mirror-measurements); these are not phone latency guarantees.
- [x] **0.3 Native consent and pairing.** Scan inside Sira, confirm the Mac, approve uploads separately from per-run library reads and preserve Mac Inbox drafts during refresh.

**Gate evidence:** Direct Wi-Fi replay delivered one restored Mac item with matching media. Physical Android and Mac pairing, authorized refresh, withdrawal and cached reads passed. The cached capture was read through the Android query API, not a Library screen. The initial refresh failure did not recur; its cause remains unknown.

## 1. Native shell and restoration — complete

Files: `K/MainActivity.kt`, `K/CaptureScreen.kt`, `K/SiraApp.kt` (**new**), `T/ShareTest.kt`, `T/NavigationTest.kt` (**new**). Do not expose empty destinations before their slices work.

- [x] Move shell navigation out of the composer. Cold launch → Library; warm return → exact screen and position; share, widget, text and voice shortcuts → one composer; delivery alert → corresponding capture. Consume incoming intents once. Back returns to the originating passage without losing drafts.
- [x] Use neutral stone chrome, paper content, regular serif prose with Android fallback, system controls, forest selection and fine separators. No desktop panes on phones. Keep search reachable while scrolling and inside the reader. Settings owns Devices and storage. Use edge-to-edge insets, predictive back and 48 dp targets.
- [x] Check compact phone, large font, dark mode, TalkBack, keyboard/IME, rotation and expanded or folded widths. Show list and detail together only when both remain legible. Test process recreation separately from rotation.

**Gate:** No duplicate shares, inaccessible controls or lost drafts across entry points. Compare rendered Android screens with the approved study, not pixel-for-pixel browser typography.

## 2. Unified capture and correction — complete

Files: `K/CaptureScreen.kt`, `K/CaptureViewModel.kt`, `K/MainActivity.kt`, `K/CaptureWidget.kt` (**new**), `android/app/src/main/AndroidManifest.xml`, `crates/kernel/src/outbox.rs`, `crates/android/src/lib.rs`, `T/DraftTest.kt`, `T/ShareTest.kt`.

- [x] Reuse the persistent draft for typed text, shared URL, multiple picker photos, voice and optional source context. Wire shortcuts and widget to the same entry path. Never start recording without explicit action and permission. Recover after interruption, revoked picker access or microphone denial.
- [x] Present original, machine extraction and reviewed text separately. Preserve original bytes. Late OCR must not overwrite human edits. Save without waiting for OCR, a title, collection, network or Mac. Reopen and verify the corrected text reaches Mac review.
- [x] Allow correction of unsent content only through a Rust transaction that excludes claimed/frozen payloads and preserves replay identity. Once offered, including a lost acknowledgement, use a linked follow-up capture rather than mutating the offered manifest. Test the edit/claim race and a retry after uncertain delivery.

**Gate:** In airplane mode save mixed media, kill the app, remove the external source and reopen the private original. Check hashes, reviewed text and retained newer draft edits. Verify one Mac import after reconnect.

**Gate evidence:** [Physical Android 17 verification](../../../openwiki/project/status-and-evidence.md#offline-capture-and-correction) used synthetic photo and audio sources and USB forwarding. On-device recognition was checked separately from delivery.

## 3. Lifecycle-aware Inbox

Files: `K/InboxScreen.kt`, `K/TransferWorker.kt`, `crates/kernel/src/mirror.rs`, `crates/android/src/lib.rs`, `mac/Inbox.swift`, `mac/KnowledgeChecks.swift`, `T/InboxTest.kt` (**new**).

- [x] Expose a bounded phone history page. Associate authorized review outcomes by destination library, origin and capture identity, never by title or time. Inspect existing processing links first; project only missing facts. Represent archive separately from note links so archive/restore cannot erase processing history.
- [x] Render All, Pending, Delivered, Processed and Archived. Unknown review is not unprocessed. Show last known status with freshness; no inferred archive from a missing row. Make retry actionable. Local history remains when the Mac archives or removes an item.
- [x] Exercise create, append, archive, restore, unavailable target, withdrawal and pair replacement. Open resulting notes only when present in the current authorized snapshot; enable that action with phase 4.

**Gate:** Upload-only users see accurate local delivery without learning Mac processing details. An authorized refresh updates the same capture, not a duplicate.

## 4. Offline Library and reader

Files: `K/LibraryMirror.kt`, `K/LibraryScreen.kt`, `K/ReaderScreen.kt`, `K/LibraryViewModel.kt` (last three **new**), `crates/android/src/lib.rs`, `crates/android/tests/DesktopClient.swift`, `T/LibraryTest.kt` (**new**).

- [x] Add bounded typed Rust operations where current JSON queries lack safe native equivalents. Keep search ranking, cursors, revision resolution and error classification in Rust. Regenerate bindings for both consumers. Cancel stale searches and restart invalid cursors without mixing snapshots.
- [x] Build Continue reading, Pinned, Recently opened and Browse for notes, sources, conversations and read-only boards. Keep recents and positions local; use stable object/revision anchors. Do not fabricate Mac rich formatting from unavailable sidecars.
- [x] Support passage search, reader return position, adjustable type and spacing, selection, source locators and explicit verified downloads. Distinguish unpaired, upload-only, empty, stale, missing attachment and refresh failure. Never make local search depend on a network request.

**Gate:** With the Mac off, search “old address”, open the DNS explanation, inspect the saved passage, return at the same position and follow the processed Inbox link. Uncached media retains its locator and explains how to fetch it.

**Gate evidence:** [API 37 emulator with the receiver stopped](../../../openwiki/project/status-and-evidence.md#offline-reader). Physical reading and API 26–27 compatibility remain unverified.

## 5. Collections and connected reading

Files: `crates/kernel/tests/recall.rs`, `crates/kernel/src/mirror.rs`, `crates/android/src/lib.rs`, `mac/Library.swift`, `mac/KnowledgeChecks.swift`, `K/LibraryScreen.kt`, `K/ReaderScreen.kt`, `K/CaptureViewModel.kt`, `T/LibraryTest.kt`.

- [x] Check existing object and relationship semantics against membership tests before adding schema. Mac creates, renames, pins and deletes optional flat collections through registered commands. Android browses and scopes searches offline. One object may appear in multiple collections; removing membership or the collection never deletes it. Preserve uncategorized items and board semantics.
- [x] Follow backlinks, saved exchanges, pinned revisions and original evidence. Select a passage → Capture a thought. Save the selected excerpt, library/object/block identifiers, revision and locator with the observation. Preserve the quote if the source changes. Do not send library-derived context to a different destination without explicit review.
- [x] Test one note in two collections, rename, removal, offline refresh and a source edited before contextual delivery. Confirm Mac review resolves the original revision rather than the latest text.

**Gate:** Complete the opening scenario in both directions using one synthetic library. No collection required at capture time.

[Verification and limits](../../../openwiki/project/status-and-evidence.md#collections-and-connected-reading) · [Screen alternatives](../../../prototype/android-phase5/index.html) · [Shared chrome](../../../prototype/android-phase5/index.html#chrome). The selected compact frame uses 16 dp margins, 4 dp corners and inline navigation. Continue reading leads the Library list. Capture a thought stays visible while reading; text size and spacing live in Reader options.

## 6. Release review and rollback — development checks complete

[Physical and host evidence, including limits](../../../openwiki/project/status-and-evidence.md#android-release-review). Native Mac checks ran separately from the physical receiver harness. Phase 0 supplied host sync baselines only; the first phone UI measurements establish a baseline rather than a comparison.

- [x] Exercise physical Android delivery, denied LAN permission, background retry, network switch, wrong pin and replacement pairing. Run native Mac restoration separately. Exercise receiver restart, interrupted media and low storage with host fault tests.
- [x] Compare host sync against Phase 0, establish the first phone search, cold open and scroll measurements, and bound Android backlog reads. No comparable Phase 0 phone timings exist.
- [x] Test prior schema fixtures, interrupted migration, reopen, replay and backup/restore, including quoted thoughts.
- [x] Repeat the phone journey through native Mac consent and review, and upgrade a populated prior APK with drafts, pairing and reading preferences. Verify interrupted pairing migration as well as database recovery. See the evidence above for the split between native text review, media transfer and simulated interruption. [Obtainium distribution](../../../openwiki/operations/devices.md#updates-with-obtainium) still requires an approved public release.

Roll back UI independently only against compatible stores. Otherwise stop writes, preserve originals/outbox, use a compatible build or verified staged restore; never downgrade a live database in place. Disable read grants to stop new reads, not to claim remote erasure.

## Check recipes

Run the affected subset from the repository root. Expected: selected tests pass, formatting clean, no new lint findings, and unchanged data after failed operations. Build scripts regenerate bindings; never edit generated files.

```sh
cargo fmt --all -- --check
cargo clippy --locked -p kernel -p receiver -p android-bridge --all-targets
cargo test --locked -p kernel --test mirror --test recovery --test recall --test views
cargo test --locked -p kernel --lib storage_full_rolls_back
cargo test --locked -p receiver --test delivery
cargo test --locked -p android-bridge --lib
./scripts/build-android.sh
(cd android && ./gradlew :app:assembleDebug :app:lintDebug :app:connectedDeviceTestAndroidTest)
bash scripts/build-mac.sh
SIRA_HOME="$(mktemp -d)" target/mac-client/Sira.app/Contents/MacOS/Sira --self-test
```

Use the [isolated verification package](../../verification/android-mac.md) only. With explicit permission, trusted LAN, selected `ANDROID_SERIAL`, `TEST_ADDRESS`, empty verification APKs and local network access, run `cargo test --locked -p receiver --test android -- --ignored --nocapture`. Expect one imported capture after replay and matching restored assets. Separately follow [native restoration checks](../../../openwiki/operations/verification.md) and [device precautions](../../../openwiki/operations/devices.md). Never enroll a personal device or expose a receiver as part of an unattended check.

## Beyond V1 — separate authorization and design review

Basic note corrections, explicit create/append and collection management require a distinct write permission, durable pending changes with stable request IDs, expected revisions and a conflict UI retaining both texts. Test concurrent Mac edits and uncertain retries before enabling writes. Keep Inbox the default. Do not add a speculative mutation queue, automatic merge or second editable library to V1.
