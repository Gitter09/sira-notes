---
type: guide
title: Where to change the system
description: Ownership boundaries and design history for contributors working across Android and Mac.
status: active
tags: [ownership, history, architecture]
sources:
  - repo://PRODUCT.md#L1-L13
  - repo://docs/superpowers/plans/2026-12-27-personal-learning.md#L5-L13
  - repo://docs/superpowers/specs/2026-12-27-client-foundation-design.md#L3-L17
  - repo://crates/kernel/src/client.rs#L6-L54
  - repo://crates/android/tests/DesktopClient.swift#L3-L27
  - repo://adapters/README.md#L3-L21
  - repo://mac/Window.swift#L1-L4
  - repo://mac/Layout.swift#L198-L211
  - repo://mac/Sessions.swift#L1-L23
  - repo://mac/App.swift#L193-L249
  - repo://mac/Inbox.swift#L58-L67
  - repo://mac/Receiving.swift#L1-L17
  - repo://crates/android/src/inbox.rs#L22-L60
  - repo://crates/android/src/receiving.rs#L32-L71
  - repo://scripts/build-mac.sh#L8-L27
---

# Where to change the system

[Wiki index](../index.md) · [Current status](status-and-evidence.md)

Start with the [product brief](../../PRODUCT.md): a reader should be able to save a thought without a title, network or classification. A successful local save and confirmed delivery are different states.

| Change | Start here | Boundary |
| --- | --- | --- |
| Add a filter to both clients | [Kernel query contract](../../crates/kernel/src/client.rs) | Keep one interpretation of the filter. Check the same fixture on the Mac and mirror. |
| Add a Mac board gesture | [Swift example](../../crates/android/tests/DesktopClient.swift) | Keep the draft gesture local. Persist the placement, not a copy of the note. |
| Show an offline attachment | [Android mirror](../../android/app/src/main/java/app/sira/android/LibraryMirror.kt) | A descriptor is not proof of a cached file. |
| Change transfer authorization | [Receiver](../../crates/receiver/src/lib.rs) | An upload grant alone must not disclose library contents. |
| Change an agent selection | [Adapter guide](../../adapters/README.md) | Host-specific selection belongs in the extension; saved identity belongs in Rust. |

## Native Mac source map

| Working on | Start here |
| --- | --- |
| Splits, tabs, and window restoration | [Layout model](../../mac/Layout.swift), [AppKit window](../../mac/Window.swift), [named workspaces](../../mac/Workspaces.swift) |
| Editor and shared document state | [Editor](../../mac/Editor.swift), [sessions](../../mac/Sessions.swift), [Swift library client](../../mac/Library.swift) |
| Commands and retrieval | [App dispatch](../../mac/App.swift), [commands](../../mac/Commands.swift), [retrieval](../../mac/Retrieval.swift), [reader](../../mac/Reader.swift) |
| Inbox and pairing | [Inbox view](../../mac/Inbox.swift), [receiving sheet](../../mac/Receiving.swift), Rust [Inbox operations](../../crates/android/src/inbox.rs) and [receiver bridge](../../crates/android/src/receiving.rs) |
| Packaging and local checks | [Mac build](../../scripts/build-mac.sh), [verification runbook](../operations/verification.md#native-mac-checks) |

Swift owns presentation, focus and workspace state. Rust owns storage, queries, revisions, provenance and receiver authorization. The app calls Rust through UniFFI, not SQLite or a CLI subprocess.

## Why the directories look this way

The [original kernel design](../../docs/superpowers/specs/2026-12-26-knowledge-kernel-design.md) and [delivery plan](../../docs/superpowers/plans/2026-12-27-personal-learning.md) describe intent, including work proposed before code existed. The [client foundation design](../../docs/superpowers/specs/2026-12-27-client-foundation-design.md) narrows the Android contract to local capture plus a read-only mirror. The shared native bridge lives in `crates/android` even for Swift. Check the [client reference](../reference/clients.md) before adding another bridge or launching CLI processes from a UI.
