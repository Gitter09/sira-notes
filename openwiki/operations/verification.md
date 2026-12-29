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
  - repo://scripts/build-mac.sh#L8-L27
  - repo://crates/receiver/Cargo.toml#L9-L12
  - repo://mac/App.swift#L6-L11
  - repo://mac/App.swift#L42-L81
  - repo://mac/App.swift#L97-L118
  - repo://mac/App.swift#L252-L277
  - repo://mac/App.swift#L329-L365
  - repo://mac/Checks.swift#L9-L24
---

# Verification and troubleshooting

[Wiki index](../index.md) · [Evidence and limits](../project/status-and-evidence.md)

## Choose the boundary

Run only the relevant command from the repository root. The desktop smoke test needs Swift on macOS. Adapter tests require Node 22 and dependencies installed from the lockfile with `npm --prefix adapters ci`.

```sh
cargo test -p kernel --test recall --test views
cargo test -p kernel --test foundation concurrent_edits_publish_only_the_winner
cargo test -p kernel --lib storage_full_rolls_back
npm --prefix adapters test
npm --prefix adapters run typecheck
```

The concurrent edit case expects one conflict. The storage case sets a page limit on a temporary database, reopens the old mirror and retries. Neither requires filling your disk or interrupting a real transfer. For direct Wi-Fi, follow the [device runbook](devices.md); ordinary Rust tests skip that hardware case.

## Native Mac checks

On macOS with the Xcode command-line tools, rustup and Perl, build from the repository root:

```sh
bash scripts/build-mac.sh
codesign --verify target/mac-client/Sira.app
```

The script builds the Rust bridge with bundled dependencies targeting macOS 14, generates its Swift bindings, runs the desktop bridge smoke client, and ad hoc signs the rebuilt app. OpenSSL is vendored and statically linked, not taken from Homebrew. Neither the deployment target nor the signature verifies launch on macOS 14.

Quit any running Sira app. Use a separate temporary directory for the self-test; for the exercise and restoration pair, reuse the **same** temporary directory so the second launch can read what the first wrote:

```sh
SIRA=target/mac-client/Sira.app/Contents/MacOS/Sira
SIRA_HOME="$(mktemp -d)" "$SIRA" --self-test

WORKSPACE="$(mktemp -d)"
SIRA_HOME="$WORKSPACE" "$SIRA" --exercise-workspace &&
  SIRA_HOME="$WORKSPACE" "$SIRA" --check-restored
```

The self-test runs checks on scratch data, including phase-specific settings, retrieval and synthetic Inbox processing. The exercise checks native window and pane actions, including splits and mixed Inbox/editor tabs; the second launch verifies persisted workspace state. The exercise requires an empty, private temporary directory, which is no longer empty when the restore check starts. Never use a real library for either check.

For manual verification, start a [disposable workspace](../quickstart.md#try-the-native-mac-workspace). Check Inbox splitting, keyboard focus and pane-level close, then move and reopen a split tab. For end-to-end pairing, use a physical phone and explicitly approve uploads on the Mac; inspect a real capture in Inbox. Neither the built-in checks nor the [earlier Wi-Fi harness](../project/status-and-evidence.md#what-has-run) verifies that Phase 3 phone-to-Inbox path.

## Diagnose before resetting

| Symptom | First action |
| --- | --- |
| An edit conflicts | Keep the draft, read the new version and compare. Don't change the expected version blindly. |
| Search pages no longer line up | Restart pagination for `stale_cursor`. For known saved text, check library identity and filters before considering `reindex`. |
| Delivery works but the library is missing | Check the separate mirror grant, then run manual sync. An upload receipt is not a mirror checkpoint. |
| The mirror is old after a storage error | Free space outside the library and retry. Don't clear app data: it also contains unsent captures. |
| The restored library seems incomplete | Check the destination and snapshot date. Keep both originals and follow [recovery](recovery.md). |
