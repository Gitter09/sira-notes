# Sira design guide

**Working draft.** Use the [prototype](../prototype/index.html) as a visual reference, not a pixel specification. [Brand guidelines](brand-guidelines.md) · [Architecture](architecture.md) · [Frontend behaviour](frontend.md)

## Start with the material

A reader photographs a passage, asks why an old DNS address still works, then develops an explanation. Weeks later, searching “old address” should recover the explanation **and** the passage that supported it. Judge the design by how easily someone can make that journey.

| Starting arrangement | First thing to see | One command away |
| --- | --- | --- |
| Notes | Current document and a compact navigator | Focus, split, compare, connections |
| Inbox | Selected original beside a working explanation | Link, append, archive, skip |
| Search | Matching passage with source and location | Preview, open beside, follow evidence |

Each window has one tab strip. A single tab shows its title directly; multiple tabs share a rounded track equally. A split belongs to its tab, with stacked icons and a hover picker for individual panes. Inbox is a normal pane. Search floats above the current tab. Keep the original visible beside the editable copy during review.

## Mac workspace references

Adapt specific patterns, not whole interfaces, assets or implementations. Sira keeps native Mac controls and gives the document priority.

- **Nimbra:** The [design rules](https://github.com/nimbra-mail/desktop/blob/main/CONTRIBUTING.md#it-matches-the-design) and [sidebar source](https://github.com/nimbra-mail/desktop/blob/main/src/sidebar.rs) inform the rail: 12 pt side insets, 30 pt rows, 8 pt corners. Hover changes colour, not geometry. Keep keyboard focus visible in the list while the linked reader updates.
- **Rex:** The [Mac screenshot](https://www.superlogical.com/ScreenshotMac.webp) informs the continuous top-and-left frame. The [Mac changelog](https://www.superlogical.com/rex/changelog?platform=mac) informs visible pane focus and Reduce Motion support. Adapt [key sequences](https://www.superlogical.com/rex/docs/customize/key-sequences) and [key modes](https://www.superlogical.com/rex/docs/customize/key-modes) as a cancellable, one-command prefix, not a persistent mode.
- **Pi Roam:** The [pane commands](https://github.com/earendil-works/pi/blob/main/apps/roam/plugins/layout/pane-commands.tsx) inform the `⌘;` prefix and the distinction between focus and layout commands. Sira uses its own suffixes and keeps the direct shortcuts.
- **Linear:** The [design refresh](https://linear.app/now/behind-the-latest-design-refresh) informs compact tabs, quiet secondary chrome and predictable placement of recurring actions.
- **Geist:** The [colour system](https://vercel.com/geist/colors) informs semantic surface, hover, selection, border and text roles, not the colour values.
- **Raycast:** The [Action Panel](https://manual.raycast.com/action-panel) informs surfacing actions and shortcuts for the current selection without crowding the workspace.

## Visual language

- Treat the workspace as a quiet writer’s desk: continuous neutral stone across the top and left, one paper workspace, and fine single separators. Use a 4 pt grid and 12 pt pane gutters. Avoid gradients, ornamental cards and redundant titles.
- Use semantic colours in light and dark appearances; check increased contrast. Use editorial ink for text and reserve forest green for selection. Keep hover, selection and keyboard focus distinct without relying on colour alone.
- Use 17 pt Georgia for prose and 28 pt regular Georgia for document titles, with a 640 pt maximum text measure. Use system type for controls: 13 pt regular rows, semibold when selected; 11 pt for secondary labels and monospaced shortcuts. Respect font scaling and script fallback.
- Distinguish original material, reviewed extraction and personal interpretation with explicit labels. Keep provenance close to the passage. Show routine delivery details on demand; keep failures visible until resolved.

## Make power discoverable

`⌘K` opens the palette. Search by intent, show the current target and display the effective shortcut beside each result. Explain disabled actions. Let users choose arguments from the keyboard and back out without changing the document. Give icon-only controls an accessible label and a tooltip with the effective shortcut where applicable. Show sequence hints only while they apply.

Use native window conventions, but keep editing deliberate. Show **Rich Text** or **Vim · Normal / Insert / Visual** for the focused editor. Never interrupt writing with autocorrection. Keep transitions brief, honour Reduce Motion and avoid animating content while the user types.

Review each arrangement with the mouse disconnected, VoiceOver, increased text size, reduced motion and a narrow window. Check empty, offline, unavailable-source and failed-save states alongside populated examples.
