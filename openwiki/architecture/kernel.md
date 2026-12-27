---
type: concept
title: Knowledge kernel
description: How SQLite stores identities and revisions, commits writes, and projects searchable records.
status: active
tags: [architecture, sqlite, revisions, search]
sources:
  - repo://crates/kernel/src/store.rs#L188-L198
  - repo://crates/kernel/migrations/0002_capture.sql#L9-L32
  - repo://crates/kernel/migrations/0003_knowledge.sql#L1-L62
  - repo://crates/kernel/migrations/0003_knowledge.sql#L92-L123
  - repo://crates/kernel/migrations/0004_recall.sql#L23-L47
  - repo://crates/kernel/src/knowledge.rs#L22-L69
  - repo://crates/kernel/src/knowledge.rs#L84-L135
  - repo://crates/kernel/src/knowledge.rs#L207-L330
  - repo://crates/kernel/tests/identity.rs#L35-L106
---

# Knowledge kernel

[Library index](../index.md) · [Knowledge API](../reference/knowledge.md) · [Recovery](../operations/recovery.md)

## Records and transactions

SQLite is authoritative. Writable library connections enable foreign keys, WAL and `synchronous=FULL`. Strict tables distinguish stable object IDs from revision IDs. A deferred foreign key ties each object's current revision to that object's version. Blocks have ordered positions; spans can pin a target revision. Relationships have separate evidence rows keyed by relationship, revision and stance.

Knowledge reads run in a read transaction. A knowledge write takes an immediate transaction and commits the mutation, change sequence, audit records and replay receipt together. Retrying the same client and request ID with the same payload and actor kind returns the saved result; reusing those IDs with changed input or actor kind conflicts.

## Revisions and retrieval

An edit checks the expected version, inserts a new revision and moves the current pointer. It also replaces the object's FTS entry in the write transaction. FTS5 indexes projected titles, bodies and aliases; it is not the record of truth. `reindex` rebuilds it from saved records.

## Canonical identities

An active merge maps a losing concept to its survivor. Live reads resolve the old ID to the survivor, and the losing title becomes a searchable alias. Historical reads with the original ID and revision still return the original object. Traversal can expose both an original target and its live target; evidence keeps its original revision even when flagged stale. Undo restores the prior identity mapping, but can conflict if affected data has changed since the merge.
