# Native Mac frontend

[Architecture](architecture.md) · [Design guide](design-guide.md) · [Backend](backend.md)

## Workspace

**Search Library** opens a floating search field. Choose a kind or type a query. Return opens a note in the editor or another result in a reader; ⌥Return opens a reader alongside the current pane. Escape dismisses search without changing tabs.

Right-click a note in the sidebar and choose **Move Note to Trash**, or press ⇧⌘Delete on the current note. Confirming removes the note from all open windows. Hover an unpinned tab to reveal its close button. Closing a tab never deletes the note.

**Inbox** opens or selects a workspace tab. Each tab keeps its own split layout. Hover a stacked tab icon and select a pane to jump to it. Right-click a tab or use the split menu for all four directions. Moving, closing and reopening a tab includes its panes.

AppKit hosts the windows, sidebar, splits, tabs, retrieval panes and TextKit editor; the floating command panel uses SwiftUI. The toolbar and note sidebar form a continuous frame around the workspace. The command palette filters note titles and command names or aliases; Quick Open and Open Note still filter note titles only. **Search Library** queries the local sample library and lists matching passages. Use Connections, History or Source References to inspect related items, the latest 100 revisions or sources for the current item.

### Read and compare

- In a results list, move with ↑ and ↓, or with `k` and `j` while the table has keyboard focus. Return opens the selected item in a read-only reader tab; ⌥Return opens it beside the list. Use **Edit Note** to open an editable note in a separate tab.
- **Linked Reader** opens a reader beside an editor or a results list. It follows the note shown in the editor or the selection in the list without taking keyboard focus as you move. It retains the last item if the leader closes. **Freeze Reader** stops following and keeps the item shown.
- Freezing a reader keeps its target; it does not turn the current note into a historical revision. To keep a particular version in view, open that revision from **History**. When evidence specifies a revision, the reader opens that revision rather than silently substituting the latest note.

Use the native workspace only with sample data. It edits single-block notes and keeps the existing `~/Library/Application Support/Sira/Phase0` data path. If you set `SIRA_HOME`, use a separate disposable directory, never a real library.

Back and Forward follow an editor tab's note history. You can pin or reorder the active tab, toggle the sidebar or focus one pane. Pinning a tab is separate from freezing a linked reader. Save Workspace captures one window's layout under a name. Open Workspace restores an independent copy in a new window; changes to that window do not update the saved snapshot. Rename and Delete manage saved snapshots and do not change notes or open windows. Snapshots remember what to open, not copies of the content.

### Build and check

From the repo root on macOS, run:

```sh
bash scripts/build-mac.sh
open target/mac-client/Sira.app
SIRA_HOME="$(mktemp -d)" target/mac-client/Sira.app/Contents/MacOS/Sira --self-test
```

The [build script](../scripts/build-mac.sh) generates the Swift bindings, runs the desktop bridge check and builds the app. `--self-test` runs the native checks in a scratch workspace; it does not replace manual checks of focus, keyboard input and restoration.

### Default bindings

Menus and the palette show the active shortcuts. Open Settings to change appearance, remap shortcuts or reset them to the defaults. Conflicting assignments are rejected.

| Action | Shortcut |
| --- | --- |
| Command Palette | ⌘K |
| Quick Open / Open Note (notes only) | ⌘P / ⌘O |
| New Note / Source References | ⌘N / ⇧⌘O |
| Search Library / Reader | ⇧⌘L / ⇧⌘R |
| Connections / History | ⌥⌘C / ⌥⌘Y |
| Linked Reader / Freeze Reader | ⌥⌘L / ⌃⌘L |
| Rename Note / Edit Note | ⇧⌘E / ⌥⌘E |
| Focus Tool / Refresh Pane | ⌥⌘F / ⌘R |
| Results: open in a reader tab / beside | Return / ⌥Return |
| Toggle Sidebar | ⌃⌘S |
| Go Back / Go Forward | ⌘[ / ⌘] |
| Settings | ⌘, |
| New Tab / Close active pane (last pane closes tab) / Reopen Closed Tab | ⌘T / ⌘W / ⇧⌘T |
| Pin or Unpin Tab | ⇧⌘P |
| Move Tab Left / Right | ⇧⌘[ / ⇧⌘] |
| New Window / Move Tab to New Window | ⇧⌘N / ⌥⌘T |
| Split Right / Split Below | ⌘D / ⇧⌘D |
| Split Left / Split Above | ⌃⌘D / ⌃⇧⌘D |
| Focus Next / Previous Pane | ⌥⌘] / ⌥⌘[ |
| Toggle Focus Pane | ⇧⌘F |
| Select Next / Previous Tab | ⌃Tab / ⌃⇧Tab |
| Grow / Shrink Pane | ⌥⌘= / ⌥⌘− |
| Save / Undo / Redo | ⌘S / ⌘Z / ⇧⌘Z |
| Save Workspace / Open Workspace | ⇧⌘S / ⌥⌘O |
| Rename Workspace / Delete Workspace | ⌥⇧⌘R / ⌥⇧⌘D |
| Switch Editing Mode | ⇧⌘M |
| Bold / Italic | ⌘B / ⌘I |
| Palette: move selection / dismiss | ↑ or ↓ / Esc |
| Palette: run the selected command | Return |
| Palette or sidebar: open the selected note in the current tab / a new tab | Return / ⌘Return |
| Sidebar: open a note in the current tab / a new tab | Click / ⌘Click |

Dismissing the palette with Esc restores the previous focus when available. ⌘Return does not run commands.

### Pane key sequence

Press `⌘;` (Command-semicolon), release it, then press one key. The sequence ends after one command and does not replace the direct shortcuts above.

| Then press | Action |
| --- | --- |
| `h` / `l` | Focus the previous / next pane |
| `v` / `s` | Split right / below |
| `⇧V` / `⇧S` | Split left / above |
| `x` / `t` | Close / new tab |
| `z` | Toggle focus on one pane; repeat the sequence to restore the layout |
| `+` / `-` | Grow / shrink the active pane |
| Esc | Cancel without changing the layout |

Outside the sequence, `j` and `k` navigate down and up only when a table has keyboard focus. They are not global navigation shortcuts and do not override text input or the editor’s Vim bindings.

### Editing modes

Rich Text uses normal macOS text editing with explicit bold and italic. Automatic spelling correction, quote and dash substitution, text replacement and completion are disabled. The mode preference persists across launches; switching defers during marked text input and uses the same document and undo history. The Mac stores formatting in a local RTF sidecar matched to the Rust note’s revision and text; only plain text is stored by Rust.

Vim is a built-in subset, not embedded Neovim. It starts in Normal mode and shows Normal, Insert or characterwise Visual mode. It supports counts on selected commands; `h/j/k/l`, `w/b/e`, `0/$`, `gg/G`; `i/a/o/A/I` and Escape; `v` with visual delete/yank; `x`, `dw`, `dd`, `yy`, `p` through one unnamed register; and `u`/Ctrl-R. There are no general operator–motion combinations, text objects, named registers, search, dot repeat, configuration or plugins.

## Capture review

Open **Inbox** from the sidebar or with ⇧⌘I. Select a capture to read the original, inspect photos or play audio. **Write Note** (⌘Return) opens the original beside an editable copy. **Insert Text from Images** uses on-device recognition. Choose a new note or an existing destination and an optional source. Saving links the note to the original; filing is separate. **Archive** moves a capture out of the queue without deleting it. Use **Archive → Restore** to return it.

**Devices → Start Receiving** listens on the local network while the sheet is open. Use **Sync → Scan Mac QR code** in Sira on Android. The code expires in five minutes. Check the phone ID and choose **Allow Uploads**. For optional library reads, [verify the fingerprint and allow access separately](../openwiki/operations/devices.md). Stop receiving or close the sheet to end the session. Closing refreshes Inbox. Captures go to the current Mac workspace library, not a separate CLI library.
