---
type: report
title: Current status and evidence
description: Distinguish physical transfer observations, synthetic tests and unbuilt product surfaces.
status: active
tags: [evidence, android, mac, limitations]
sources:
  - repo://docs/verification/android-mac.md#L1-L24
  - repo://crates/receiver/tests/android.rs#L11-L26
  - repo://crates/receiver/tests/android.rs#L86-L106
  - repo://android/app/src/androidTest/java/local/learning/TransferTest.kt#L35-L64
  - repo://crates/android/tests/DesktopClient.swift#L3-L27
  - repo://crates/kernel/tests/foundation.rs#L179-L205
  - repo://docs/superpowers/plans/2026-12-27-personal-learning.md#L145-L158
  - repo://docs/frontend.md#L7-L39
  - repo://docs/frontend.md#L91-L103
  - repo://mac/Checks.swift#L9-L24
  - repo://mac/App.swift#L252-L277
  - repo://mac/App.swift#L329-L355
  - repo://mac/KnowledgeChecks.swift#L142-L161
  - repo://scripts/build-mac.sh#L8-L27
---

# Current status and evidence

[Wiki index](../index.md) · [Verification](../operations/verification.md) · [Repository map](repository-map.md)

## What has run

**Android 17, 2026-12-27.** The [earlier device report](../../docs/verification/android-mac.md) covers offline capture, delivery and a fresh hotspot connection. Its upload-only instructions predate the optional [library mirror](../architecture/sync.md).

In the later physical mirror check, the isolated verification app timed out until the user granted local-network access. Direct Wi-Fi then completed the synthetic round trip in **1.59 seconds**, without USB forwarding. This is one observed run, not a latency guarantee. The [device case](../../android/app/src/androidTest/java/local/learning/TransferTest.kt) rejects a wrong pin, retries after dropping a receipt, reads the mirrored capture and compares a downloaded asset. The [Mac harness](../../crates/receiver/tests/android.rs) checks for one Inbox item and verifies both restored asset hashes.

**Mac.** The [Swift smoke client](../../crates/android/tests/DesktopClient.swift) created a note and a board, placed the note, and reopened the board at sequence 3. That checks persistence through native bindings, separately from the app.

**Native macOS, 2026-12-29.** Native interaction checks, workspace restoration, and code signing passed on the development Mac. The workspace exercise checks all four split directions (Right and Below in the editor, Left and Above in Inbox), mixed Inbox/editor panes, and closing, detaching and reopening a split Inbox tab. The native self-test uses synthetic data; its Inbox fixture checks creation and append through the bridge and saving subsequent edits. These are local checks, not a phone pairing run. See [how to repeat them](../operations/verification.md#native-mac-checks).

## Native Mac scope

- **Phase 0 — Workspace and editor:** nested splits, multiple windows, independent pane selection and scroll positions, and shared document sessions with autosave, undo and failed-save recovery. Only single-block notes are editable; Vim is an experimental subset, and rich formatting stays in a local sidecar.
- **Phase 1 — Workspace shell:** named layouts, pinnable and reorderable tabs, per-tab history, command palette, Quick Open, remappable shortcuts and appearance.
- **Phase 2 — Retrieval:** passage search, Connections, History and Source References, plus linked and frozen readers. Open a revision from History when the exact historical version matters.
- **Phase 3 — Capture review:** Inbox in a regular split-capable tab, original photo/audio inspection, on-device image text recognition, draft review, linked note creation or append with optional source, and archive/restore. The Mac receiver requires explicit approval after QR pairing; this permits capture upload, not library reads.

## What remains open

- Validate long-running background delivery and automatic recovery across network changes. A new connection on a hotspot does not establish either.
- Evaluate retrieval on a real library. The [generated workload](../../crates/kernel/tests/foundation.rs) measures local work, not network or rendering time.
- Physical Android pairing through the Phase 3 Mac Devices sheet remains unverified. The earlier direct Wi-Fi result used a different harness; it does not exercise real photo/audio review or image recognition in the app.
- The vendored OpenSSL build targets macOS 14 and does not require Homebrew OpenSSL. That target and successful signing do not establish runtime compatibility on macOS 14; older macOS runtime coverage is unverified.
- The browser selection adapter and model-assisted retrieval remain [planning topics](../../docs/superpowers/plans/2026-12-27-personal-learning.md). Android cannot edit the mirrored library.
