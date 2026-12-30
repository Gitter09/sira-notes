---
type: architecture
title: Capture delivery and offline mirror
description: Two independent sync flows with distinct permissions, retention and recovery.
status: active
tags: [sync, privacy, offline]
sources:
  - repo://crates/kernel/src/mirror.rs#L30-L43
  - repo://crates/kernel/src/mirror/history.rs#L25-L100
  - repo://crates/kernel/src/outbox.rs#L96-L205
  - repo://crates/kernel/tests/correction.rs#L45-L140
  - repo://android/app/src/main/java/app/sira/android/TransferWorker.kt#L20-L130
  - repo://crates/receiver/src/lib.rs#L25-L119
  - repo://crates/receiver/src/lib.rs#L168-L217
  - repo://android/app/src/main/java/app/sira/android/LibraryMirror.kt#L19-L114
  - repo://android/app/src/main/java/app/sira/android/PairDevice.kt#L23-L134
  - repo://android/app/src/main/java/app/sira/android/TransferClient.kt#L87-L143
  - repo://crates/kernel/tests/mirror.rs#L13-L102
  - repo://crates/kernel/src/mirror/edits.rs#L1-L100
  - repo://crates/receiver/tests/mirror.rs#L150-L205
  - repo://crates/kernel/src/mirror.rs#L303-L466
  - repo://crates/receiver/tests/android.rs#L82-L106
  - repo://docs/knowledge.md#L17-L27
---

# Capture delivery and offline mirror

[Wiki index](../index.md) · [Device setup](../operations/devices.md) · [Native clients](../reference/clients.md)

**Receiver identity.** The enrollment code includes the Mac’s public DER certificate in Base64 and its SHA-256 fingerprint. Android verifies the fingerprint, uses that certificate as the sole platform TLS trust anchor and checks the exact leaf even after an address change. A [one-time rescan](../operations/devices.md) adds the certificate to an older pairing only if its stored fingerprint and library match. It neither consumes the enrollment token nor grants access.

**Android → Mac: capture delivery.** The phone keeps originals and a persistent outbox. Background work retries network failures; **Sync now** can also retry items needing attention. The phone records delivery only after accepting a matching receipt. Retrying an interrupted commit does not create a second Inbox item.

Each drain reads up to 50 pending IDs at a time in creation order, through the library sequence at the start of the run. Advancing past an item needing attention does not remove it or block later pages. New captures belong to the next run. Rust checks the quoted passage’s library on every claim, even when restore has cleared the outbox route.

If a quote belongs to another library, manual sync leaves it pending and continues with the remaining captures and library refresh.

**Correction and delivery compete for one write lock.** Before the first claim, a correction updates the local capture revision, manifest digest and search index together. A claim permanently freezes the payload before the sender reads it. If the claim wins, a correction creates a separate pending capture linked to the unchanged original. Losing a receipt, changing destinations or [restoring a backup](../operations/recovery.md) never unfreezes it.

**Mac → Android: read-only mirror.** Pairing alone grants uploads, not reads. **Inbox → Devices → Allow Library Access** or `receive --mirror "$ORIGIN"` authorizes one active pairing for this run. Rust checks the origin, TLS client certificate pin and destination library for every request. Each pairing gets a fresh selection ID per run, so a stale action cannot authorize a replacement even if its certificate is unchanged. Withdrawal denies future reads without disabling uploads. Mirror access shares the entire visible text library, including saved conversations, history, evidence and attachment descriptors, not just the phone's captures.

**Sync now** reports delivery and library refresh separately. A pending upload can retry in the background while an authorized refresh succeeds, even with nothing delivered. Cancellation, a changed pairing or an identity failure stops the run before refresh. Background work only uploads. Inbox reads visible capture statuses together on resume and transfer or pairing changes. Only the capture actively uploading shows Sending; an interrupted claim is pending, not delivered.

After bootstrap, a checkpoint requests changed rows and removals. If the receiver no longer recognizes the checkpoint after restart or a lost reply, Android retries with a digest inventory. Limits are 32 MiB for the inventory and 64 MiB per delta, including bootstrap. Invalid or interrupted refreshes leave the previous snapshot readable.

Mirror-only indexes are created transactionally on open. A recognized checkpoint with unchanged sequence needs no row comparison. For [measured costs](../project/status-and-evidence.md#incremental-document-edits), distinguish three paths:

- **Plain edits.** The phone advertises support with an `edits:` prefix on the opaque checkpoint. For 1–256 consecutive document edits on a known base, Rust reads the affected objects, revisions, references, actors and change records. It requires the prior visible object headers in that base. It sends a format 2 patch, not another inventory. Titles, block text and references qualify; user-facing history still calls these operations updates.
- **Structural or visibility changes.** Any other change, including a move, trash, merge, older generic update or longer batch, uses the full format 1 comparison. Only differing rows cross the wire. Unprefixed clients always get format 1.
- **Receiver restart or lost response.** An unknown checkpoint gets HTTP 428. The phone sends its canonical format 1 inventory. Older receivers also take this path for a prefixed key. Sending a patch never counts as acknowledgement.

The patch digest binds the previous checkpoint, library, sequence, removals and additions. It checks a transition, not every untouched row. Foreign keys remain enforced at commit. Search, changed rows, row count and checkpoint commit together. The checkpoint is not a credential: every request still requires the active run grant.

Attachments are fetched by digest on demand (up to 256 MiB) and verified before caching. Removals reach the phone on successful refresh. Forgetting or replacing a pairing removes the mirror and downloaded files, not phone originals. Stopping or revoking the receiver cannot erase data already on an offline phone.

## Phone history

Only a matching destination library, receipt, origin, capture ID and manifest digest associate Mac review with a phone original. Creating or appending a note supplies an accepted `derived_from` link. A hidden note contributes only a processing marker on the visible capture, not the note's identity. Archive and restore change Inbox membership independently. A missing Mac capture cannot remove the local copy or imply archive. Withdrawal stops new reads; the last authorized snapshot retains its original refresh time. Changing pairs does not transfer the snapshot.

## Offline recovery

The first open of an older populated mirror can rebuild search to align its row identifiers with objects. This is local and transactional. A format 2 checkpoint is stored separately so a previous client requests the full inventory rather than using a stale base. A subsequent format 1 write invalidates the edit metadata.

The version 3 mirror upgrades to version 4 offline, rebuilding search in the migration transaction. Other incompatible versions need **Sync now** with a library read grant. The phone keeps the old files and publishes a separate copy only after checking identity, sequence, inventory, references and search. An interrupted replacement is not selected just because its files exist. Allow space for both copies. Don't delete the phone's capture queue to recover a mirror.

“Library refreshed. Old downloads still need cleanup” means the new snapshot committed. Removed attachments are no longer available through the reader, but bytes may remain on disk. Opening the mirror retries cleanup. This is not a secure erase guarantee.

See [native sync usage](../../docs/knowledge.md#native-clients-and-offline-reading).
