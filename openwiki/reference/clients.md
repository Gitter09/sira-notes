---
type: reference
title: Native client contracts
description: Swift and Kotlin interfaces to the shared Rust library, including board writes and offline reads.
status: active
tags: [swift, kotlin, uniffi, boards]
sources:
  - repo://crates/android/src/reader.rs#L1-L65
  - repo://crates/kernel/src/mirror/reader.rs#L1-L145
  - repo://android/app/src/main/java/app/sira/android/LibraryScreen.kt#L35-L155
  - repo://android/app/src/main/java/app/sira/android/ReaderScreen.kt#L66-L196
  - repo://crates/kernel/src/mirror/history.rs#L5-L100
  - repo://android/app/src/main/java/app/sira/android/SiraApp.kt#L19-L72
  - repo://crates/kernel/src/client.rs#L6-L54
  - repo://crates/android/src/lib.rs#L46-L165
  - repo://crates/android/src/lib.rs#L182-L275
  - repo://android/app/src/main/java/app/sira/android/LibraryMirror.kt#L19-L96
  - repo://scripts/build-mac.sh#L1-L27
  - repo://scripts/build-android.sh#L1-L20
  - repo://crates/android/tests/DesktopClient.swift#L1-L40
  - repo://crates/android/src/inbox.rs#L19-L67
  - repo://crates/android/src/receiving.rs#L1-L73
  - repo://mac/Library.swift#L10-L67
  - repo://docs/knowledge.md#L9-L37
---

# Native client contracts

[Wiki index](../index.md) · [Mac workspace](../architecture/workspace.md) · [Sync architecture](../architecture/sync.md) · [Device setup](../operations/devices.md)

**Swift (Mac).** `scripts/build-mac.sh` builds the Rust bridge with the `desktop` feature, generates Swift bindings in `target/mac-client/swift`, runs a disposable-library command-line smoke test, and builds and ad-hoc signs `target/mac-client/Sira.app` for macOS 14 or later. The smoke test checks the bridge, not the app UI. `Store.open` opens an existing library; `Store.init` creates one. Use `Store.query` for reads and `Store.mutate` for `create`, `update`, `capture` or `relate`. Mutations use CLI-style JSON: stable `client_id`, distinct `request_id` per action, and the same ID and payload for an uncertain retry. The app's Swift `Library` actor wraps the Rust bridge; the current editor saves text changes only to single-block notes and supplies both block and note versions.

**Mac Inbox and receiving.** `inboxPage` pages active or archived captures, `inboxMedia` resolves their local attachments, and `inboxArchive` toggles archival. `inboxProcess` creates a linked note or appends to an existing note, optionally associating a source, and returns the destination note ID. The desktop receiver reports paired phones with their origins, certificate fingerprints and current read access. `decideReceivingPairing` approves uploads only. Pass the selected phone’s run-specific ID to `setReceivingAccess` to allow or end reads. Do not persist that ID.

**Kotlin (Android).** `Store` handles the phone's own captures, private staged files, Inbox and delivery receipts. `LibraryMirror.query(context, request)` reads the paired Mac projection locally without networking; `refresh` and `fetch` are separate suspend calls. The mirror does not expose library mutations. Keep storage and network work off the UI thread.

Android opens Library on a fresh launch. Capture and Inbox work without pairing. Open **Settings → Devices** to sync; Settings also shows available phone storage. Sharing opens the same draft over the current screen. Back returns to that screen without saving a second capture. Android restores navigation separately from the durable draft.

`Store.correctCapture` takes the expected capture manifest, replacement comment, URL and reading context as a metadata object, and a stable request ID. Repeat the same request after an uncertain result. The returned ID identifies the revised capture or a new linked follow-up. Refresh before editing again after a conflict. Neither operation replaces attachments or edits the paired Mac library.

Long-press Sira or add **Sira Capture** to the home screen. **Text note** focuses the existing draft. **Voice note** brings the recording control into view; tap **Record audio** to start. Neither shortcut saves or sends anything.

**Settings → Delivery notifications** is off by default. Enable it and allow Android notifications to receive a quiet alert after the Mac acknowledges a capture. Tap to open that phone original; Back returns to the previous screen. Alerts omit capture contents. Delivery does not imply Mac review or a library refresh. Blocking alerts never blocks saving or delivery.

**Inbox history.** `Store.historyPage` returns up to 50 phone originals, newest first. Pass `next` as `before` for older results or supply a capture ID for a notification. Pending includes items needing attention. Delivered can overlap Processed and Archived. A missing review is unknown, not evidence of an untouched capture. The snapshot time is the phone's last successful refresh, not the time of a Mac edit.

`HistoryRow.noteId` identifies a visible resulting note only after receipt and snapshot identity match. A processed capture may have no available note. Never derive a destination from a title or from delivery alone.

**Offline reader.** `LibraryMirror.shelf` returns up to 20 results and an opaque cursor. Replace the displayed page if `restarted` is true. Open the hit with `readPage(id, revision, offset)` to start at the matching passage. Keep the resolved revision for subsequent pages. `readingTitles` resolves up to 64 phone shortcuts against the current snapshot; hidden items have no entry. The phone remembers positions and pins per pairing, not a second copy of the text. A digest identifies an original, not a completed download. See [offline reading](../operations/devices.md#reading-offline).

`refresh` returns a typed result, not a Boolean. `CLEANUP_PENDING` is a committed snapshot. `PUBLICATION_UNCONFIRMED` means a replacement is visible but its directory sync failed; sync again. `DENIED` leaves an existing compatible snapshot alone, and `REBUILD_REQUIRED` means an incompatible snapshot still needs an authorized fresh copy. See [offline recovery](../architecture/sync.md#offline-recovery).

**Read state.** Swift `Store.query` and Android `LibraryMirror.query` accept `status`, `read`, `history`, `search`, `resolve` and `connections`. Example: `{"operation":"read","arguments":{"id":"<object-id>"}}`. A reply carries `api_version`, `library_id`, `sequence` and `result` from one snapshot. Query `status` on resume; Android's sequence is the last committed Mac projection, not the capture queue state.

**Boards.** Create an object with `kind: "board"`. Read it for the version, placements and lines. Edit via `update` with `action: "board"`, board ID, `expected_version`, write IDs and an `op`: place, move, remove, line, undo or promote. Moving or removing a placement leaves its note intact; promoting a visual line into a relation requires human confirmation. The Swift test creates a note and board, places the note, then reopens and reads the board.

See the [library guide](../../docs/knowledge.md#native-clients-and-offline-reading) for example payloads.

## Collections and connected reading

Mac creates a `collection` and edits its revision with `action: collection`, an expected version and `op: rename`, `pin` or `membership`. Trash removes the collection from browsing, not the objects. Membership is optional and nonexclusive. The phone's `shelf` accepts a collection ID; the scope applies to the parent item after passage matches and before pagination. [Scope and replay checks](../../crates/kernel/tests/mirror.rs).

**Capture a thought** keeps the observation separate from `metadata.passage` (library, object, revision, anchor, locator and quoted text). Saving binds the outbox entry to that library. A different pairing cannot redirect it, even on manual retry. Mac Inbox resolves the saved revision or shows the quote with the original marked unavailable. Older receivers that reject new metadata require an update; keep the phone original.
