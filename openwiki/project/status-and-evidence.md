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
---

# Current status and evidence

[Wiki index](../index.md) · [Verification](../operations/verification.md) · [Repository map](repository-map.md)

## What has run

**Android 17, 2026-12-27.** The [earlier device report](../../docs/verification/android-mac.md) covers offline capture, delivery and a fresh hotspot connection. Its upload-only instructions predate the optional [library mirror](../architecture/sync.md).

In the later physical mirror check, the isolated verification app timed out until the user granted local-network access. Direct Wi-Fi then completed the synthetic round trip in **1.59 seconds**, without USB forwarding. This is one observed run, not a latency guarantee. The [device case](../../android/app/src/androidTest/java/local/learning/TransferTest.kt) rejects a wrong pin, retries after dropping a receipt, reads the mirrored capture and compares a downloaded asset. The [Mac harness](../../crates/receiver/tests/android.rs) checks for one Inbox item and verifies both restored asset hashes.

**Mac.** The [Swift smoke client](../../crates/android/tests/DesktopClient.swift) created a note and a board, placed the note, and reopened the board at sequence 3. That demonstrates persistence through native bindings, not a finished editor.

## What remains open

- Validate long-running background delivery and automatic recovery across network changes. A new connection on a hotspot does not establish either.
- Evaluate retrieval on a real library. The [generated workload](../../crates/kernel/tests/foundation.rs) measures local work, not network or rendering time.
- The desktop shell, browser selection adapter and model-assisted retrieval are [planning topics](../../docs/superpowers/plans/2026-12-27-personal-learning.md), not prerequisites for today's capture and search workflows. Android cannot edit the mirrored library.
