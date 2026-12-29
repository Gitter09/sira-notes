<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/hero-dark.png">
  <img alt="Sira · सिरा — Learn the way you think. A learning workspace for Mac and Android. The Mac preview shows a DNS explanation beside its original source." src="assets/readme/hero-light.png" width="100%">
</picture>

<p align="center">
  <a href="openwiki/quickstart.md#try-the-native-mac-workspace">Build the Mac preview</a> ·
  <a href="openwiki/operations/devices.md">Set up Android</a> ·
  <a href="openwiki/index.md">Explore the guides</a> ·
  <a href="#roadmap">Roadmap</a>
</p>

---

## One question, more than one way in

**Why does my browser still load the old website?**

You might sketch the path from your browser to the server. Someone else might ask an agent to challenge their explanation. The interesting part comes when the agent asks, *“Which machine cached that address?”* Suddenly the sketch needs another box, and the first sentence of your explanation needs a rewrite.

That is what we are building Sira for: a composable workspace where you can move between writing, sketching, and working with an agent without rebuilding the context each time—or losing the original source that started the thought.

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/workflow-compose-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="assets/readme/workflow-compose-light.svg">
  <img alt="Sira composable learning vision: move freely between sketching the path, challenging your draft with an agent, and explaining in your own words while anchored to the original question" src="assets/readme/workflow-compose-light.svg" width="100%">
</picture>

---

## How the source preview works today

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/workflow-loop-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="assets/readme/workflow-loop-light.svg">
  <img alt="Sira source preview workflow: offline capture on Android, split-pane composition and revision history on Mac, and explicit OMP, Pi, and read-only MCP integration" src="assets/readme/workflow-loop-light.svg" width="100%">
</picture>

<br>

- **On Mac**, open the sample DNS note, press **⌘D** to split the workspace, and put the source excerpt beside your draft. Keep the original in view while you rewrite the explanation. [Explore the workspace](docs/frontend.md)
- **On Android**, save a question, photo, link or recording offline—no tags, OCR, network or running Mac required. Send it to a paired Mac when you are ready; the original stays on your phone. [Set up capture](openwiki/operations/devices.md)
- **With an agent**, choose the exact excerpt of an OMP or Pi conversation worth keeping and review it before saving, or let an MCP client read saved material. [Connect an agent](openwiki/reference/agents.md)

> **Preview limits:** Build from source and use sample data only in the Mac app. Native editing supports single-block notes; rich formatting stays local. Drawing and workspace-wide agent interaction are part of the [product vision](PRODUCT.md), not available in this preview. [What’s been tested](openwiki/project/status-and-evidence.md)

---

## Different ways of learning

Every arrangement below is captured directly from the native Mac source preview in both Light and Dark appearances using synthetic sample data.

### Recall across notes, captures, and exchanges

Search once (`⇧⌘L`) to surface matching notes, offline captures, and saved conversation turns side by side with a live linked reader—so checking provenance never breaks your place.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/gallery-search-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="assets/readme/gallery-search-light.png">
  <img alt="Sira passage recall showing matches across notes, captures, and saved conversation messages beside a live linked reader" src="assets/readme/gallery-search-light.png" width="100%">
</picture>

<br>

### Review saved agent exchanges beside your work

Browse explicitly approved OMP and Pi conversation excerpts in their own pane while keeping the surrounding library intact. Nothing is scraped in the background or imported without review.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/gallery-exchange-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="assets/readme/gallery-exchange-light.png">
  <img alt="Sira conversations browser showing an explicitly reviewed OMP exchange beside a linked reader" src="assets/readme/gallery-exchange-light.png" width="100%">
</picture>

<br>

### Compose the desk from the keyboard

Open the command palette (`⌘K`) to jump between notes, split panes, save named workspace layouts, or inspect connections—every shortcut stays visible right beside the action.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/gallery-palette-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="assets/readme/gallery-palette-light.png">
  <img alt="Sira native command palette open above a split workspace showing discoverable keyboard actions" src="assets/readme/gallery-palette-light.png" width="100%">
</picture>

---

## Roadmap

Checked items are available in the source preview. The rest are goals, not release dates.

- [x] Capture a thought, photo or recording offline on Android.
- [x] Write beside an original source and revisit earlier revisions on Mac.
- [x] Save selected agent exchanges and give MCP clients read-only access.
- [ ] Sketch a diagram beside a note and link its parts to the sources behind it.
- [ ] Ask an agent to challenge an explanation using only the material you select.
- [ ] Install Sira on Mac and Android without building from source.

[What would help you learn?](https://github.com/Gitter09/sira-notes/discussions/categories/ideas)

## Your library, your choices

No cloud account required. Pairing allows uploads, including queued captures. Separately enabling the Android mirror shares **all visible library text**, including saved conversations, for offline reading. Revoking access cannot erase a disconnected copy. [Backups and exports](openwiki/operations/recovery.md) are not a substitute for secure storage; exports are unencrypted.

## Visual identity and design

Sira's mark, semantic light/dark palette, typography, platform icons, and `1280 × 640` [social preview](assets/social-preview.png) are documented in the [brand guidelines](docs/brand-guidelines.md) and [design guide](docs/design-guide.md).

## Join the community

[Ask a question](https://github.com/Gitter09/sira-notes/discussions/categories/q-a) · [Share your setup](https://github.com/Gitter09/sira-notes/discussions/categories/show-and-tell) · [Report a problem](SUPPORT.md) · [Contribute](CONTRIBUTING.md)

Use synthetic examples when sharing your workspace. See our [code of conduct](CODE_OF_CONDUCT.md) and [private security reporting guide](SECURITY.md).

[Try the CLI](openwiki/quickstart.md#try-the-cli) · [Read the release history](CHANGELOG.md)

## License

Copyright © 2026 Gitter09. Sira’s original source is licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`), without warranty. Third-party components retain their own terms. The Android build uses Google ML Kit for text recognition; review its redistribution terms before distributing compiled apps.
