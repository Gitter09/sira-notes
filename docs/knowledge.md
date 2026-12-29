# Using a local Sira library

Choose a private local directory for the library. Only run `init` for a new library:

```sh
LIB="$HOME/Knowledge"
knowledge --library "$LIB" init
```

Use `--json` for operations that take one JSON object on stdin and return one JSON reply on stdout. On success the reply contains `ok: true` and a `result`. On failure it contains an error code and the process exits nonzero. For writes, use a stable `client_id` and a new `request_id` for each distinct action. Reuse the same ID and payload when retrying an uncertain write.

## Native clients and offline reading

Run `scripts/build-mac.sh` to generate and exercise Swift bindings in `target/mac-client/swift`. `scripts/build-android.sh` generates Kotlin bindings and both Android libraries. The Swift build enables desktop writes; the Android mirror has no mutation entry point. Run storage and network calls off the UI thread.

`Store.query` on Mac and `LibraryMirror.query` on Android accept the same request, for example `{"operation":"search","arguments":{"text":"old address"}}`. Read operations are `status`, `read`, `history`, `search`, `resolve`, `connections`. The reply includes `api_version`, `library_id`, `sequence` and `result` from one snapshot. Use `{"operation":"status"}` on resume to detect changes. Android's sequence is the last committed Mac projection, not the local capture queue. Use `Store.mutate` on Mac with `create`, `update`, `capture` or `relate` and the same write request as the CLI.

Pair normally for uploads. To share the entire visible text library, match the phone ID and fingerprint in Android **Sync**, then choose **Inbox → Devices → Allow Library Access** on the Mac. For the CLI instead, stop the receiver and restart with the **paired phone origin UUID** shown during pairing:

```sh
knowledge --library "$LIB" receive --mirror "$ORIGIN"
```

Only that pairing can read, and only for this run. Use manual Sync on Android, even with an empty inbox. The first refresh downloads saved text, conversations, history, evidence and attachment descriptors. Subsequent refreshes send a checkpoint and transfer changed rows and removals; after a receiver restart or lost reply, the phone sends a digest inventory instead of downloading all content again. A failed refresh leaves the old mirror available. The current transfer limits are 32 MiB for the recovery inventory and 64 MiB per delta, including bootstrap.

`LibraryMirror.fetch(context, digest)` downloads one verified attachment on demand (up to 256 MiB). Deletions take effect after a successful refresh. Forgetting or replacing the pairing removes the phone mirror and downloaded files, not locally captured originals. Stopping or revoking access on the Mac cannot erase an offline phone.

## Boards

Create with `{"kind":"board","title":"Study"}` plus write IDs. Use `update` with `action: "board"`, board `id`, `expected_version`, write IDs and `op`:

- `place`: `object_id`, `x`, `y`. `move`: `placement_id`, `x`, `y`. `remove`: `placement_id`.
- `line`: `from` and `to` placement IDs. `undo`: restore the preceding snapshot as a new version.
- `promote`: `line_id`, `predicate`, `confirmed: true`, optional evidence. Requires human review and returns the relation receipt.

Read a board to get `placements` and `lines`. An unavailable target does not delete its placement. Moving or removing a placement never changes a note or its citations.

## Recall and identity

`search --json` accepts literal `text`, `kind`, `inbox`, `type_id`, inclusive creation dates `date_from` and `date_to` (`YYYY-MM-DD` UTC), and `property: {"property_id":"…","value":…}`. Results include `matched_fields`, parent IDs and excerpt locators. `knowledge --library "$LIB" reindex` rebuilds search without changing saved records.

`connections --json` accepts `id`, `direction` (`in`, `out`, `both`), `basis`, `predicate`, `depth` (1–3) and `budget` (1–500 edges). Each path identifies its assertions and evidence revisions. For search and connections, repeat the query with `cursor` set to `next_cursor`. Restart on `stale_cursor`. If `reason` is `budget_exhausted`, narrow the query. Default page size is 20; maximum 100.

Use `resolve --json` with `title` for title and alias candidates, or `adapter`, `origin_namespace` and `external_id` for an exact match. To review a concept merge, pass `id` and `survivor_id` instead. Inspect duplicate edges, self-links, cycles and conflicting fields. Only a human should issue `update --json` with `action: "merge"`, the same IDs and the preview's `sequence` as `preview_sequence`. Historical reads still use the original ID and revision. Undo with `action: "undo_merge"`, the original `id` and the merge reply's `sequence` as `merge_sequence`. A conflict means the affected data changed; review it again.

Other `update` actions use `id` and the usual write IDs:
- `alias`: add a `spelling`. `trash` and `restore` require `expected_version` on the parent object.
- `define_property`: on a type concept, supply `name` and `value_kind` (`text`, `number`, `boolean`, `date`, `url`, `select`, `multi_select`). Selections require distinct string IDs in `options`.
- `set_membership`: attach a shared `property_id` to a type concept. `set_type`: assign a `type_id` to an object. Both take `enabled`; disabling retains saved values.
- `set_property`: supply `property_id` and `value`. To replace a value, include its current `expected_value` from `read`.

## Notes, Inbox and links

```sh
printf '%s\n' '{"client_id":"terminal","request_id":"note-1","kind":"note","title":"DNS","text":"Why is the old address still cached?"}' |
  knowledge --library "$LIB" create --json
printf '%s\n' '{"inbox":true}' | knowledge --library "$LIB" search --json
```

The search form includes different kinds of Inbox items. `inbox --json` keeps the legacy capture listing.

Copy the note's `result.id` into `NOTE_ID`. The read reply gives the current `version` and revision ID. Use that version as `expected_version` when editing; if the version changed, read the object again before deciding what to write.

```sh
printf '{"id":"%s"}\n' "$NOTE_ID" | knowledge --library "$LIB" read --json
printf '{"client_id":"terminal","request_id":"note-2","action":"edit","id":"%s","expected_version":1,"title":"DNS cache expiry"}\n' "$NOTE_ID" |
  knowledge --library "$LIB" update --json
```

Set `TARGET_ID` to the ID of another saved object to connect the note to it:

```sh
printf '{"client_id":"terminal","request_id":"link-1","subject":"%s","predicate":"about","target":"%s"}\n' "$NOTE_ID" "$TARGET_ID" |
  knowledge --library "$LIB" relate --json
printf '{"id":"%s"}\n' "$NOTE_ID" | knowledge --library "$LIB" connections --json
```

## Capture a selected conversation

Capture only messages you intend to save. The OMP and Pi adapter workflow is documented in [adapters/README.md](../adapters/README.md). For a manual capture, provide a stable profile, session and entry identity. Mark gaps instead of inventing omitted context.

```sh
knowledge --library "$LIB" capture --json <<'JSON'
{"api_version":1,"client_id":"terminal","request_id":"selection-1","kind":"conversation","host":"manual","profile":"local","session_id":"dns-study","messages":[{"entry_id":"question-1","role":"user","text":"Why is the old address still cached?","gap":false},{"entry_id":"answer-1","parent_key":"question-1","role":"assistant","text":"A cached answer can survive until its TTL expires.","gap":false}]}
JSON
```

## Read from an MCP client

Configure a local stdio MCP client to launch `knowledge --library /absolute/path/to/library mcp`. The selected library is fixed for the life of the process. The server exposes `knowledge_read`, `knowledge_history`, `knowledge_search`, `knowledge_resolve` and `knowledge_connections` only. Use the CLI for writes and administrative operations. An older library must be upgraded by a normal local CLI operation before MCP can open it.

## Export or back up

```sh
knowledge --library "$LIB" export --dest "$HOME/knowledge-jsonl"
knowledge --library "$LIB" export --dest "$HOME/knowledge-markdown" --format markdown
knowledge --library "$HOME/Knowledge-imported" import --source "$HOME/knowledge-jsonl"
knowledge --library "$LIB" backup "$HOME/knowledge-backup"
```

JSONL preserves records and assets for import into a fresh library; Markdown is for reading, not restoration. Exports can contain private text and assets and are not encrypted. Keep an operational backup separately. Close other writers and verify a backup before upgrading; opening an older library with a normal CLI operation can trigger migration. Do not copy or sync the live SQLite file as a backup.
