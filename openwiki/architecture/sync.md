---
type: architecture
title: Capture delivery and offline mirror
description: Two independent sync flows with distinct permissions, retention and recovery.
status: active
tags: [sync, privacy, offline]
sources:
  - repo://android/app/src/main/java/local/learning/TransferWorker.kt#L20-L130
  - repo://crates/receiver/src/lib.rs#L25-L119
  - repo://crates/receiver/src/lib.rs#L168-L217
  - repo://android/app/src/main/java/local/learning/LibraryMirror.kt#L19-L114
  - repo://android/app/src/main/java/local/learning/PairDevice.kt#L54-L89
  - repo://crates/kernel/tests/mirror.rs#L13-L102
  - repo://crates/receiver/tests/android.rs#L82-L106
  - repo://docs/knowledge.md#L17-L27
---

# Capture delivery and offline mirror

[Wiki index](../index.md) · [Device setup](../operations/devices.md) · [Native clients](../reference/clients.md)

**Android → Mac: capture delivery.** The phone keeps originals and a persistent outbox. Background work retries network failures; **Sync now** can also retry items needing attention. The phone records delivery only after accepting a matching receipt. Retrying an interrupted commit does not create a second Inbox item.

**Mac → Android: read-only mirror.** Pairing alone grants uploads, not reads. `receive --mirror "$ORIGIN"` opts one active pairing into reads for that receiver run. The TLS client certificate pin and destination library must match the grant; revocation blocks future access, and re-pairing does not inherit the grant. Mirror access shares the entire visible text library, including saved conversations, history, evidence and attachment descriptors, not just the phone's captures.

**Sync now** reports delivery and library refresh separately. A pending upload can retry in the background while an authorized refresh succeeds, even with nothing delivered. Cancellation, a changed pairing or an identity failure stops the run before refresh. Background work only uploads. Inbox reads visible capture statuses together on resume and transfer or pairing changes. Only the capture actively uploading shows Sending; an interrupted claim is pending, not delivered.

After bootstrap, a checkpoint requests changed rows and removals. If the receiver no longer recognizes the checkpoint after restart or a lost reply, Android retries with a digest inventory. Limits are 32 MiB for the inventory and 64 MiB per delta, including bootstrap. Invalid or interrupted refreshes leave the previous snapshot readable.

Attachments are fetched by digest on demand (up to 256 MiB) and verified before caching. Removals reach the phone on successful refresh. Forgetting or replacing a pairing removes the mirror and downloaded files, not phone originals. Stopping or revoking the receiver cannot erase data already on an offline phone.

See [native sync usage](../../docs/knowledge.md#native-clients-and-offline-reading).
