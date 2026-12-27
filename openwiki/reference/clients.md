---
type: reference
title: Native client contracts
description: Swift and Kotlin interfaces to the shared Rust library, including board writes and offline reads.
status: active
tags: [swift, kotlin, uniffi, boards]
sources:
  - repo://crates/kernel/src/client.rs#L6-L54
  - repo://crates/android/src/lib.rs#L46-L148
  - repo://crates/android/src/lib.rs#L182-L275
  - repo://android/app/src/main/java/local/learning/LibraryMirror.kt#L19-L96
  - repo://scripts/build-mac.sh#L1-L14
  - repo://scripts/build-android.sh#L1-L20
  - repo://crates/android/tests/DesktopClient.swift#L1-L27
  - repo://docs/knowledge.md#L9-L37
---

# Native client contracts

[Wiki index](../index.md) · [Sync architecture](../architecture/sync.md) · [Device setup](../operations/devices.md)

**Swift (Mac).** `scripts/build-mac.sh` builds the Rust bridge with the `desktop` feature, generates Swift bindings in `target/mac-client/swift`, and runs a command-line smoke test. `Store.open` opens an existing library; `Store.init` creates one. Use `Store.query` for reads and `Store.mutate` for `create`, `update`, `capture` or `relate`. Mutations use CLI-style JSON: stable `client_id`, distinct `request_id` per action, and the same ID and payload for an uncertain retry. This is a native API and smoke test, not a desktop application.

**Kotlin (Android).** `Store` handles the phone's own captures, private staged files, Inbox and delivery receipts. `LibraryMirror.query(context, request)` reads the paired Mac projection locally without networking; `refresh` and `fetch` are separate suspend calls. The mirror does not expose library mutations. Keep storage and network work off the UI thread.

**Read state.** Swift `Store.query` and Android `LibraryMirror.query` accept `status`, `read`, `history`, `search`, `resolve` and `connections`. Example: `{"operation":"read","arguments":{"id":"<object-id>"}}`. A reply carries `api_version`, `library_id`, `sequence` and `result` from one snapshot. Query `status` on resume; Android's sequence is the last committed Mac projection, not the capture queue state.

**Boards.** Create an object with `kind: "board"`. Read it for the version, placements and lines. Edit via `update` with `action: "board"`, board ID, `expected_version`, write IDs and an `op`: place, move, remove, line, undo or promote. Moving or removing a placement leaves its note intact; promoting a visual line into a relation requires human confirmation. The Swift test creates a note and board, places the note, then reopens and reads the board.

See the [library guide](../../docs/knowledge.md#native-clients-and-offline-reading) for example payloads.
