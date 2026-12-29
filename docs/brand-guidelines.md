# Sira visual identity and brand guidelines

[Design guide](design-guide.md) · [Product brief](../PRODUCT.md) · [README](../README.md)

![Sira brand identity overview sheet](../assets/brand/brand-sheet.png)

## Brand idea

**Learn the way you think.** Sira (सिरा — *thread-end, strand, point of origin*) is a quiet, composable learning workspace where every explanation traces back to its original source. Its identity rejects neon AI tropes and crowded productivity dashboards in favor of the tactile calm of a writer's desk and fine print publishing.

## Logo mark and wordmark

The Sira mark is built on a `64 × 64` unit grid (`4 pt` base unit) with exact 180° rotational symmetry:

- **Upper pane (Forest / Sage):** The anchored original material, capture, or source.
- **Lower pane (Editorial Ink / Warm Paper):** Your working explanation and active desk.
- **Central node (`r = 5`):** The *sira* — the provenance origin that binds original material to evolving understanding, separated from both panes by a uniform `5.5`-unit breathing channel.

### Master assets

| Asset | Light theme | Dark theme | Use |
| --- | --- | --- | --- |
| Icon mark | [sira-mark-light.svg](../assets/brand/sira-mark-light.svg) | [sira-mark-dark.svg](../assets/brand/sira-mark-dark.svg) | Avatars, favicons, badges, compact headers |
| Monochrome mark | [sira-mark-mono.svg](../assets/brand/sira-mark-mono.svg) | [sira-mark-mono.svg](../assets/brand/sira-mark-mono.svg) | Single-color stamps, menu bar, themed Android icons |
| Horizontal wordmark | [sira-wordmark-light.svg](../assets/brand/sira-wordmark-light.svg) | [sira-wordmark-dark.svg](../assets/brand/sira-wordmark-dark.svg) | Navigation bars, docs, partner mentions |
| Editorial colophon | [sira-colophon-light.svg](../assets/brand/sira-colophon-light.svg) | [sira-colophon-dark.svg](../assets/brand/sira-colophon-dark.svg) | README header (`Sira \| सिरा`), release notes |
| macOS app icon | [sira-app-icon-mac-light.svg](../assets/brand/sira-app-icon-mac-light.svg) | [sira-app-icon-mac.svg](../assets/brand/sira-app-icon-mac.svg) | macOS `824 × 824` inset squircle (`185 px` radius) |
| Android adaptive icon | [sira-app-icon-android-fg.svg](../assets/brand/sira-app-icon-android-fg.svg) | [sira-app-icon-android-bg.svg](../assets/brand/sira-app-icon-android-bg.svg) | `108 × 108` adaptive icon (`66 × 66` safe zone) |

### Clearspace and restraint

- Maintain at least **½ mark width** of clearspace around the icon and lockups.
- Minimum digital size is **16 px** for the mark alone and **28 px** height for the horizontal wordmark.
- Pair `सिरा` as a quiet secondary colophon (never larger or heavier than the Latin serif `Sira`).
- Do not add neon glows, drop shadows on flat marks, gradients inside the mark geometry, or rotate the mark out of its upright architectural axis.

## Semantic color system

Colors derive directly from the native workspace tokens in [mac/Window.swift](../mac/Window.swift) and [prototype/shell.css](../prototype/shell.css).

| Role | Light mode | Dark mode | Usage |
| --- | --- | --- | --- |
| Paper surface | `#FFFEFB` | `#191A1B` | Primary reading and writing canvas |
| Chrome / stone | `#F1F1EE` | `#202122` | Continuous top-and-left frame, plinths, secondary panels |
| Editorial ink | `#222421` | `#ECECE8` | Primary typography, active mark pane |
| Muted ink | `#646A60` | `#9CA399` | Provenance metadata, captions, secondary chrome |
| Hairline rule | `#DFDFD7` | `#2C2F2D` | 1 px pane dividers, card borders, diagram connectors |
| Primary accent | `#35634D` | `#A9D4B6` | Selection, origin node, active provenance links |
| Soft accent fill | `#E3ECE4` | `#212E27` | Selected rows, highlighted source nodes |

Reserve forest green / sage mint for **meaningful state**: active selection, provenance anchors, and key structural connectors. Never flood a layout with green backgrounds.

## Typography

- **Display & prose serif:** `Iowan Old Style`, `Georgia`, serif — regular weight (`400`), tight editorial tracking (`-0.02em` on display sizes). Used for the `Sira` wordmark, document titles, and reading prose.
- **Interface sans:** macOS system sans (`-apple-system`, `SF Pro Text`) / Android Roboto — crisp `13 pt` rows, `11 pt` secondary labels.
- **Metadata & shortcuts mono:** `SF Mono`, `ui-monospace`, Menlo — uppercase micro-labels (`10–11 px`, `+0.08em` tracking), keyboard chords (`⌘D`, `⌘K`, `⇧⌘L`), and revision stamps.
- **Devanagari colophon:** `ITF Devanagari` / `Noto Serif Devanagari` — regular weight, muted ink tone, paired after a hairline rule (`Sira | सिरा`).

## Illustration, diagrams, and screenshot framing

- **Social preview:** Use the [1280 × 640 brand card](../assets/social-preview.png) for link sharing. Keep the mark large and the message short enough to read at thumbnail size. Upload it in GitHub’s repository settings; committing the image alone does not change the share card.
- **README hero:** Center the bilingual lockup, headline and platform line above a cropped native split workspace. Use the [paper](../assets/readme/hero-light.png) or [charcoal](../assets/readme/hero-dark.png) version with the same composition. Keep setup links as live text below the image.

- **Editorial diagrams:** Flat `1 px` hairlines on warm paper / deep charcoal with subtle `24 px` dot fields, crisp rounded geometry (`6–10 px`), and explicit labels distinguishing **Source preview** from **Product vision**. No heavy drop shadows, no glossy cards, no generic stock graphics.
- **Native screenshot framing:** Always capture real layouts from the built application in both **Aqua (Light)** and **Dark Aqua (Dark)** appearances using synthetic sample data. Frame screenshots on a calm neutral plinth (`#F1F1EE` light / `#141516` dark) with subtle `1 px` inner borders and soft diffused elevation—never tilt windows in 3D perspective.
- **GitHub theme parity:** Every visual in [README.md](../README.md) uses `<picture>` with `prefers-color-scheme: dark` and `prefers-color-scheme: light` sources so assets integrate natively across both GitHub themes.
