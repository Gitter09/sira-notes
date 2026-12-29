# Sira architecture

[Frontend](frontend.md) · [Backend](backend.md) · [Database](database.md) · [Design guide](design-guide.md)

## What exists

Android captures material offline and can read an authorised copy of the Mac library. Rust owns knowledge operations. The native Mac sample app in [`mac/`](../mac/) uses the Swift UniFFI bindings; the [desktop bridge check](../crates/android/tests/DesktopClient.swift) is separate from the GUI. The [HTML prototype](../prototype/index.html) uses browser-local data and is neither the Mac runtime nor a storage format.

## Mac workspace through Phase 3

- **Workspace:** Each window has one tab strip. Each tab owns a split tree of editors, readers, Inbox or other tools. Search floats above the workspace. The current arrangement is saved separately from knowledge in `workspace.json`. See [workspace architecture](../openwiki/architecture/workspace.md) for migration, focus and close behavior.
- **Capture review:** Inbox can sit beside an editor. The owner can inspect originals, create or append a linked note, and archive or restore a capture. The Devices sheet authorizes uploads, not mirror reads.
- **Named layouts:** A snapshot describes one window and references items by ID; it does not copy or roll back their content. Opening it restores a new window without modifying the snapshot or replacing an existing window.
- **Retrieval:** Swift presents paginated kernel results for search, connections, sources and revision history. Readers are read-only. An explicit evidence revision identifies a historical version of the item even if the current note has changed.
- **Linked readers:** A reader can follow one editor or list pane in its window; it does not follow another reader. A selection update changes the reader target without changing keyboard focus. Freezing removes the link and keeps the last target, including any revision already specified.
- **Settings:** Appearance and shortcut preferences apply to the app, not individual layouts. Menus and the command palette use the same effective shortcuts.
- **Editing:** Views of the same note share a TextKit document session and undo manager across windows. The app edits single-block notes, journals drafts locally and uses revision checks rather than overwriting newer changes.
- **Persistence:** Swift calls Rust through UniFFI off the UI thread. Rust persists note text and revisions. Rich formatting is local to this Mac workspace: `editor-state` stores RTF sidecars keyed by note ID, used only when the revision and text match. Formatting is not part of the knowledge or sync model.

Use sample data for development. The default workspace retains `~/Library/Application Support/Sira/Phase0`; use a disposable `SIRA_HOME` for checks. See [Frontend](frontend.md#build-and-check) for build, launch and `--self-test` commands.

## Later proposals

Borrow [Pi Roam’s](https://pi.dev/roam) composability, not its web runtime or multiplayer model. General media browsing outside Inbox, a native board editor and user-defined views remain proposals. Board persistence already exists in Rust.
