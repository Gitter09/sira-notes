---
type: runbook
title: Verification and troubleshooting
description: Focus checks on the failing boundary and protect the original library.
status: active
tags: [tests, troubleshooting, safety]
sources:
  - repo://crates/kernel/tests/foundation.rs#L26-L38
  - repo://crates/kernel/tests/foundation.rs#L220-L260
  - repo://crates/kernel/src/mirror.rs#L544-L579
  - repo://crates/kernel/tests/recall.rs#L79-L87
  - repo://crates/android/tests/DesktopClient.swift#L3-L27
  - repo://adapters/package.json#L1-L16
  - repo://docs/knowledge.md#L38-L44
  - repo://docs/verification/android-mac.md#L14-L24
---

# Verification and troubleshooting

[Wiki index](../index.md) · [Evidence and limits](../project/status-and-evidence.md)

## Choose the boundary

Run only the relevant command from the repository root. The desktop smoke test needs Swift on macOS. Adapter tests require Node 22 and dependencies installed from the lockfile with `npm --prefix adapters ci`.

```sh
cargo test -p kernel --test recall --test views
cargo test -p kernel --test foundation concurrent_edits_publish_only_the_winner
cargo test -p kernel --lib storage_full_rolls_back
bash scripts/build-mac.sh
npm --prefix adapters test
npm --prefix adapters run typecheck
```

The concurrent edit case expects one conflict. The storage case sets a page limit on a temporary database, reopens the old mirror and retries. Neither requires filling your disk or interrupting a real transfer. For direct Wi-Fi, follow the [device runbook](devices.md); ordinary Rust tests skip that hardware case.

## Diagnose before resetting

| Symptom | First action |
| --- | --- |
| An edit conflicts | Keep the draft, read the new version and compare. Don't change the expected version blindly. |
| Search pages no longer line up | Restart pagination for `stale_cursor`. For known saved text, check library identity and filters before considering `reindex`. |
| Delivery works but the library is missing | Check the separate mirror grant, then run manual sync. An upload receipt is not a mirror checkpoint. |
| The mirror is old after a storage error | Free space outside the library and retry. Don't clear app data: it also contains unsent captures. |
| The restored library seems incomplete | Check the destination and snapshot date. Keep both originals and follow [recovery](recovery.md). |
