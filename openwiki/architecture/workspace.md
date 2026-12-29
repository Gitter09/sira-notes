---
type: architecture
title: Mac workspace
description: How Sira groups and restores Mac panes, shares editor state, and routes Inbox, Search and Close.
status: active
tags: [macos, appkit, workspace, inbox]
sources:
  - repo://mac/App.swift#L125-L142
  - repo://mac/App.swift#L370-L514
  - repo://mac/App.swift#L573-L625
  - repo://mac/App.swift#L689-L740
  - repo://mac/App.swift#L789-L842
  - repo://mac/Layout.swift#L3-L20
  - repo://mac/Layout.swift#L175-L258
  - repo://mac/Layout.swift#L336-L366
  - repo://mac/Layout.swift#L405-L445
  - repo://mac/Window.swift#L163-L212
  - repo://mac/Window.swift#L236-L302
  - repo://mac/Window.swift#L330-L382
  - repo://mac/Window.swift#L560-L616
  - repo://mac/Window.swift#L700-L768
  - repo://mac/PaneBar.swift#L59-L75
  - repo://mac/PaneBar.swift#L326-L372
  - repo://mac/Editor.swift#L72-L88
  - repo://mac/Editor.swift#L191-L196
  - repo://mac/Library.swift#L39-L53
  - repo://mac/Sessions.swift#L42-L152
  - repo://mac/Sessions.swift#L193-L352
  - repo://mac/Sessions.swift#L402-L429
  - repo://mac/Inbox.swift#L55-L90
  - repo://mac/Inbox.swift#L212-L259
  - repo://mac/Inbox.swift#L295-L311
  - repo://mac/SearchPopup.swift#L84-L126
  - repo://mac/SearchPopup.swift#L280-L319
---

# Mac workspace

[Wiki index](../index.md) · [Native client contracts](../reference/clients.md)

## Windows, tabs and panes

Each AppKit `WorkspaceWindow` owns a Swift `Desk`: its frame, sidebar preference, and ordered strip of `WorkspaceTab` groups. Each top-level tab owns one split tree and remembers its active pane. Internal split nodes store orientation and divider ratio; each leaf selects a `Tab` describing its editor, Inbox or other tool. A split can go left, right, above or below. Moving a workspace tab to a new window moves the whole group, not just the active leaf. Swift owns this presentation state; the Rust library remains authoritative for note content and revisions.

## Layout migration and restore

Older saves stored one split tree per window, with background tabs in individual leaves. If `Desk` decodes a save without `groups`, it keeps the visible selection of each leaf together in one workspace tab, preserving the split tree and active pane. Other leaf tabs become separate top-level tabs; a promoted tab no longer follows a pane in its old group.

At launch and when opening a saved workspace, restoration repairs duplicate content-tab IDs, prunes navigation history for missing notes, supplies a fallback editor where necessary, and repairs pane selection and split ratios. Non-editor tool targets are separate from the backing document fallback. Save and Quit atomically write the open arrangements to `workspace.json` after flushing edits. An undecodable layout is moved aside as `workspace-damaged-<uuid>.json`; startup can then use a default arrangement.

## Shared documents and recovery

All windows use the same `Sessions` instance. Editors for one note share `NSTextStorage` and an undo manager, not their text views, selection or scroll position. The window snapshots view positions into the individual content tabs. Closing a view does not discard the note session.

Edits journal a draft under `editor-state` before debounced autosave. A single save worker uses versioned Rust writes and keeps newer edits dirty when they arrive during a save. The journal records attempted text so a restart can recognize a write that committed before Swift acknowledged it. Formatting is stored in a local sidecar and reused only if both the note version and plain text match. A version conflict or missing original sends edits into a separate `Recovered — …` note instead of overwriting an external edit. Failed saves report an error and leave Quit incomplete; Quit temporarily blocks input while it flushes edits and writes the arrangement.

## Inbox and focus

Inbox selects an existing Inbox pane in the current window or opens a workspace tab there. It uses the same split, move and restore model as other pane kinds. The window receives an Inbox factory at initialization, hosts the SwiftUI view, and caches it by content-tab UUID while that tab belongs to the window. Refresh requests during a load or an open sheet collapse into one deferred reload. A failed read preserves the last successful rows, selection, archive mode and pagination. The note sheet holds its capture independently of the queue.

Processing can create a linked note or append to an existing one. It flushes pending edits before writing and will not overwrite a destination session that became dirty during the write. If the write succeeded but reloading failed, the sheet retries the reload, not the mutation. Opening the processed note adds an editor tab in the Inbox's owning window.

Clicking a pane makes it active, including when the click lands inside hosted Inbox content. Pane navigation also changes the active leaf; the window updates the focus indicator and routes first-responder focus to the editor, tool or Inbox. Focus Pane temporarily displays only the active leaf without removing the splits from the saved layout.

## Search and close

Library Search is a child popup, not a new workspace tab. Escape or an outside click dismisses it and restores the prior responder. Opening an ordinary live note uses the owning window's normal note-opening route; other hits open a reader tab. Option-Return opens the hit in a reader split. Until a hit opens, Search leaves the workspace arrangement unchanged.

- The tab-strip close cross appears on hover where there is room. It closes the entire group, subject to the pin guard. Reopen restores the most recently closed group during the current app run.
- The Close command (by default Command-W) dismisses Search first. In a split it removes only the active leaf and collapses that divider; this is not added to the closed-group stack. In an unsplit tab it uses the group close path.
- Closing a window with its window control removes that window from the open arrangement. If only one workspace window remains, its window close is refused; the final workspace tab also stays open. Use Quit to save the arrangement and exit.
- Closing is not deletion. Move to Trash is a separate, confirmed action that flushes edits, performs a versioned Rust mutation and removes the trashed note from workspace layouts on success.
