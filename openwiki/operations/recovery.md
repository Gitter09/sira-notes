---
type: runbook
title: Backup, restore and interchange
description: Recover a library from an operational snapshot or move saved content using JSONL.
status: active
tags: [operations, backup, recovery, interchange]
sources:
  - repo://crates/kernel/migrations/0005_capture_freeze.sql#L1-L2
  - repo://crates/cli/src/main.rs#L67-L89
  - repo://crates/cli/src/main.rs#L167-L176
  - repo://crates/kernel/src/backup.rs#L20-L187
  - repo://crates/kernel/src/interchange.rs#L81-L148
  - repo://crates/kernel/src/interchange.rs#L200-L224
  - repo://crates/kernel/tests/recovery.rs#L95-L146
  - repo://crates/kernel/tests/interchange.rs#L33-L88
  - repo://docs/knowledge.md#L92-L101
---

# Backup, restore and interchange

[Library index](../index.md) · [Kernel](../architecture/kernel.md) · [Knowledge API](../reference/knowledge.md)

## Operational recovery

Set `LIB` to the active library, `SNAPSHOT` to a new backup directory and `RECOVERED` to a different, nonexistent library directory. Destination parents must exist; do not run `init` before restoring.

```sh
knowledge --library "$LIB" backup "$SNAPSHOT"
knowledge --library "$RECOVERED" restore "$SNAPSHOT"
```

Backup pins a SQLite read snapshot and copies verified assets, including those referenced only by historical revisions. Do not copy the live SQLite file. Restore rejects SQLite journal sidecars, checks integrity, foreign keys and capture manifests, verifies assets, and migrates older snapshots in staging. It clears saved outbox destination bindings and retry state. Restore into a separate directory and inspect it before switching clients. Before upgrading an active library, close other writers and verify a backup.

**Corrections after recovery.** Schema 5 treats all older outbox entries as possibly offered. Restore also freezes entries that were unsent at backup time because delivery may have happened since. Retry the unchanged original or save a linked correction. Do not clear the freeze marker to make an item editable.

## Offline interchange

Use new directories for `JSONL`, `IMPORTED` and `MARKDOWN`.

```sh
knowledge --library "$LIB" export --dest "$JSONL" --format jsonl
knowledge --library "$IMPORTED" import --source "$JSONL"
knowledge --library "$LIB" export --dest "$MARKDOWN" --format markdown
```

JSONL is a portable export of saved records and assets. Import preserves library identity, history and replay receipts, rebuilds search and does not restore pending transfers. Markdown is for reading and cannot be imported. Exports are unencrypted and may include private text and assets; keep an operational snapshot separately.

## Failure safety

Destinations are staged and published without replacing existing directories. A corrupt snapshot asset fails before publication; import validates records and assets before publication as well. A failure reported after publication can leave a destination present (the parent directory is synced after rename). Inspect it rather than assuming the destination is absent; keep the original library and snapshot intact.

## Verifying a bundled SQLite upgrade

The rusqlite 0.44 update replaces the bundled SQLite build. It does not change Sira's schema or backup and interchange formats. `cargo check --locked --tests` verifies Rust compilation, not compatibility with existing libraries.

Before releasing the upgrade, use a disposable library created with the previous build. Include a searchable note and an attachment referenced by a historical revision. Open the library with the new build, verify search, write and reopen a note in WAL mode, then create a backup and restore into a separate directory. Also restore a snapshot made by the previous build. Check that restored attachments match their original digests and that library history and search still work. Verify interrupted writes and replay on disposable data, and build both native clients, including the macOS 14 target. Do not use a personal library for these checks.

## Offline interchange

Use new directories for `JSONL`, `IMPORTED` and `MARKDOWN`.

```sh
knowledge --library "$LIB" export --dest "$JSONL" --format jsonl
knowledge --library "$IMPORTED" import --source "$JSONL"
knowledge --library "$LIB" export --dest "$MARKDOWN" --format markdown
```

JSONL is a portable export of saved records and assets. Import preserves library identity, history and replay receipts, rebuilds search and does not restore pending transfers. Markdown is for reading and cannot be imported. Exports are unencrypted and may include private text and assets; keep an operational snapshot separately.

## Failure safety

Destinations are staged and published without replacing existing directories. A corrupt snapshot asset fails before publication; import validates records and assets before publication as well. A failure reported after publication can leave a destination present (the parent directory is synced after rename). Inspect it rather than assuming the destination is absent; keep the original library and snapshot intact.
