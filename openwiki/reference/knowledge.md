---
type: reference
title: Knowledge API
description: JSON requests for notes, revision evidence, search, traversal and reviewed concept merges.
status: active
tags: [cli, notes, evidence, search, identity]
sources:
  - repo://crates/cli/src/main.rs#L101-L132
  - repo://docs/knowledge.md#L38-L75
  - repo://crates/kernel/tests/relations.rs#L221-L259
  - repo://crates/kernel/tests/traversal.rs#L36-L83
  - repo://crates/kernel/tests/identity.rs#L35-L106
---

# Knowledge API

[Library index](../index.md) · [Kernel](../architecture/kernel.md) · [Recovery](../operations/recovery.md)

Run `knowledge --library "$LIB" COMMAND --json` with one JSON object on stdin. Read the reply's `result`. Replace uppercase strings below with IDs from prior replies. Use a fresh `request_id` for each distinct write and the same IDs and payload for retries.

## Notes and evidence

| Command | JSON input |
| --- | --- |
| `create` | `{"client_id":"cli","request_id":"n1","kind":"note","title":"DNS","text":"Cache lifetime follows TTL."}` |
| `read` | `{"id":"NOTE"}` |
| `update` | `{"client_id":"cli","request_id":"n2","action":"edit","id":"NOTE","expected_version":1,"title":"DNS expiry"}` |
| `relate` | `{"client_id":"cli","request_id":"e1","subject":"NOTE","predicate":"about","target":"CONCEPT","evidence":[{"revision_id":"REV","stance":"supports"}]}` |

Use the version returned by `read`, not a guessed version. Take `REV` from the specific supporting revision; subsequent edits do not move the evidence. To read that text, pass `{"id":"NOTE","revision_id":"REV"}`.

## Retrieval

- `search`: `{"text":"cache","kind":"note","limit":10}`. Text is literal; hits report matched fields.
- `connections`: `{"id":"NOTE","direction":"out","predicate":"about","depth":2,"budget":50}`. Paths identify assertions and evidence revisions. Depth is 1–3; the edge budget is 1–500.

Pass `next_cursor` as `cursor` with the same query. Start over on `stale_cursor`; narrow a traversal on `budget_exhausted`.

## Review a merge

1. `resolve`: `{"id":"DUPLICATE","survivor_id":"KEEP"}`. Inspect the preview for duplicate edges, self-links, cycles and conflicting fields.
2. A human sends `update`: `{"client_id":"cli","request_id":"m1","action":"merge","id":"DUPLICATE","survivor_id":"KEEP","preview_sequence":42}`. Use the preview's actual `sequence` instead of `42`.
3. To undo, send `update` with `action: "undo_merge"`, the losing `id`, a new request ID, the same client ID and the merge reply's `sequence` as `merge_sequence`. On conflict, review the affected data again.
