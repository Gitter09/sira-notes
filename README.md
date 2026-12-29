<h1 align="center">Sira · सिरा</h1>
<p align="center"><strong>Learn the way you think.</strong></p>

Sira is an open-source learning workspace for Mac and Android. Start with a question, put your sources beside your notes, and work out an answer in your own words.

<p align="center"><a href="openwiki/quickstart.md#try-the-native-mac-workspace">Build the Mac preview</a> · <a href="openwiki/operations/devices.md">Set up Android</a> · <a href="openwiki/index.md">Explore the guides</a></p>

![Sira’s native Mac preview showing a worked explanation of why an old DNS address still works, with its source in the sidebar](docs/mac-preview.png)

## One question, more than one way in

**Why does my browser still load the old website?**

You might sketch the path from your browser to the server. Someone else might ask an agent to challenge their explanation. The interesting part comes when the agent asks, *“Which machine cached that address?”* Suddenly the sketch needs another box, and the first sentence of your explanation needs a rewrite.

That’s what we’re building Sira for: a workspace where you can move between writing, drawing and working with an agent without rebuilding the context each time. You choose where to start and what belongs together.

## Try the source preview

**On Mac**, open the sample DNS note, press **⌘D** to split the workspace, then open the source excerpt in the second pane. Keep the original in view while you rewrite the explanation. [Explore the workspace](docs/frontend.md)

**On Android**, save a question, photo, link or recording offline. Send it to a paired Mac when you’re ready. The original stays on your phone. [Set up capture](openwiki/operations/devices.md)

**With an agent**, choose the part of an OMP or Pi conversation worth keeping. Review it before saving, or let an MCP client read saved material. [Connect an agent](openwiki/reference/agents.md)

> **Preview limits:** Build from source and use sample data only in the Mac app. Native editing supports single-block notes; rich formatting stays local. Drawing and workspace-wide agent interaction are part of the [product vision](PRODUCT.md), not available in this preview. [What’s been tested](openwiki/project/status-and-evidence.md)

## Your library, your choices

No cloud account required. Pairing allows uploads, including queued captures. Separately enabling the Android mirror shares **all visible library text**, including saved conversations, for offline reading. Revoking access cannot erase a disconnected copy. [Backups and exports](openwiki/operations/recovery.md) are not a substitute for secure storage; exports are unencrypted.

## Join the community

[Ask a question](https://github.com/Gitter09/sira-notes/discussions/categories/q-a) · [Share your setup](https://github.com/Gitter09/sira-notes/discussions/categories/show-and-tell) · [Report a problem](SUPPORT.md) · [Contribute](CONTRIBUTING.md)

Use synthetic examples when sharing your workspace. See our [code of conduct](CODE_OF_CONDUCT.md) and [private security reporting guide](SECURITY.md).

[Try the CLI](openwiki/quickstart.md#try-the-cli) · [Read the release history](CHANGELOG.md)

## License

Copyright © 2026 Gitter09. Sira’s original source is licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`), without warranty. Third-party components retain their own terms. The Android build uses Google ML Kit for text recognition; review its redistribution terms before distributing compiled apps.
