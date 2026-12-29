# Backend integration — living draft

[Workspace architecture](architecture.md) · [Native client contracts](../openwiki/reference/clients.md) · [Library examples](knowledge.md)

## Available today

Swift and Kotlin call the shared Rust backend; neither UI should open SQLite or duplicate validation or sync rules. On Mac, Swift `Store.open` opens an existing library and `Store.init` creates one. `Store.query` supports `status`, `read`, `history`, `search`, `resolve`, and `connections`. `Store.mutate` supports `create`, `update`, `capture`, and `relate`, including version-checked board edits. The binding and command-line smoke test exist; the native workspace is proposed.

On Android, Kotlin `Store` manages local captures, staged files, the Inbox, and delivery receipts. `LibraryMirror.query` supports the same reads against the offline, read-only Mac projection. Mirror refresh and on-demand attachment fetch are separate suspend calls. Failed refreshes leave the last committed mirror readable.

## UI boundary and recovery

Run storage and network calls off the UI thread; publish results on the UI thread and discard responses for a superseded view or query. Read replies include `api_version`, `library_id`, `sequence`, and `result` from one snapshot. Query `status` on resume; the phone's mirror sequence is not capture delivery status.

Distinguish validation errors, conflicts, and uncertain delivery. Keep a stable `client_id` and a distinct `request_id` per write action. Retry an uncertain write with the same ID and payload; after a conflict, reread and reconcile before issuing a new action. Don't overwrite a newer revision silently. Restart pagination on `stale_cursor`.

## Proposed Mac editor

Version-checked edits and revision reads exist, but they don't define the editor workflow. Specify the editable unit and save granularity, how unsaved drafts survive navigation or relaunch, and how undo and conflict resolution preserve local changes. Check each workflow against the existing contracts before assuming a new backend operation is needed.

## Phone permissions

On Android 17, pairing and LAN sync need Local Network permission. Explain why before asking, distinguish denial from receiver unreachability, and keep local capture and offline reading usable without it. See [device setup](../openwiki/operations/devices.md) and [sync and privacy](../openwiki/architecture/sync.md).
