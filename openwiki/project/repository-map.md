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
---

# Where to change the system

[Wiki index](../index.md) · [Current status](status-and-evidence.md)

Start with the [product brief](../../PRODUCT.md): a reader should be able to save a thought without a title, network or classification. A successful local save and confirmed delivery are different states.

| Change | Start here | Boundary |
| --- | --- | --- |
| Add a filter to both clients | [Kernel query contract](../../crates/kernel/src/client.rs) | Keep one interpretation of the filter. Check the same fixture on the Mac and mirror. |
| Add a Mac board gesture | [Swift example](../../crates/android/tests/DesktopClient.swift) | Keep the draft gesture local. Persist the placement, not a copy of the note. |
| Show an offline attachment | [Android mirror](../../android/app/src/main/java/local/learning/LibraryMirror.kt) | A descriptor is not proof of a cached file. |
| Change transfer authorization | [Receiver](../../crates/receiver/src/lib.rs) | An upload grant alone must not disclose library contents. |
| Change an agent selection | [Adapter guide](../../adapters/README.md) | Host-specific selection belongs in the extension; saved identity belongs in Rust. |

## Why the directories look this way

The [original kernel design](../../docs/superpowers/specs/2026-12-26-knowledge-kernel-design.md) and [delivery plan](../../docs/superpowers/plans/2026-12-27-personal-learning.md) describe intent, including work proposed before code existed. The [client foundation design](../../docs/superpowers/specs/2026-12-27-client-foundation-design.md) narrows the Android contract to local capture plus a read-only mirror. The shared native bridge lives in `crates/android` even for Swift. Check the [client reference](../reference/clients.md) before adding another bridge or launching CLI processes from a UI.
