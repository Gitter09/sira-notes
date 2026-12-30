# Sira — agent working contract

Read this file, then [OpenWiki quickstart](openwiki/quickstart.md). Use the [index](openwiki/index.md) to find the owning guide, source and checks. Read the relevant [learnings](openwiki/LEARNINGS.md) before repeating an investigation. Source and executable checks take precedence over prose. Historical plans are not current requirements.

## What we build

Sira is a personal learning library, not a background collector. A reader chooses a passage, photo, recording or exchange, saves it offline, then develops an explanation on the Mac. They must be able to find the original again. A fast capture must not require tags, OCR, a network connection or a running Mac. See [product brief](PRODUCT.md).

## Non-negotiable boundaries

- Rust owns knowledge, validation, revisions, persistence, indexing, relationships, authorization and synchronization rules. Neither native UI opens SQLite or duplicates those rules. Add a bounded typed operation to the shared contract if a client lacks one. Regenerate bindings through the build; never hand-edit generated files.
- The Mac edits the authoritative library. Android owns its local capture queue and reads an explicitly authorized offline projection. Local save, acknowledged delivery and mirror refresh are distinct. Never silently broaden an upload grant to include reads.
- Preserve originals, provenance and pinned revisions. Never silently overwrite a newer edit. Treat changes to schema, backup, receipts, identity, pairing and sync as data migrations: read the recovery path and test old data, interrupted work and replay before shipping.
- Swift owns windows, groups, focus and cursor state, not knowledge. Route application actions through the existing command registry. Multiple views of one note share content, not selection. Keep Android native too. The HTML prototype is a design study, not a third production client.
- Capture only explicitly reviewed conversation excerpts. Do not enable adapters globally, enroll a device, expose a receiver, migrate a real library or publish anything without authorization.

## Where to work

| Change | Owner and first read |
| --- | --- |
| Storage, search, evidence, boards, interchange | `crates/kernel/` · [kernel](openwiki/architecture/kernel.md) · [recovery](openwiki/operations/recovery.md) |
| Enrollment, delivery, mirror | `crates/receiver/` · [sync](openwiki/architecture/sync.md) · [device runbook](openwiki/operations/devices.md) |
| CLI and read-only MCP | `crates/cli/` · [knowledge examples](docs/knowledge.md) |
| Swift/Kotlin boundary | `crates/android/` serves **both** clients · [contracts](openwiki/reference/clients.md) |
| Desktop | `mac/` · [workspace](openwiki/architecture/workspace.md) · [interaction guide](docs/frontend.md) · [design](docs/design-guide.md) |
| Phone | `android/` · [hardware evidence](docs/verification/android-mac.md) |
| OMP and Pi extensions | `adapters/` · [review and import](openwiki/reference/agents.md) |

## Change and verification loop

1. Identify the observable failure or desired workflow. Read its callers and owning checks. Add a regression case for a new failure mode, preferably at the actual consumer. Do not test incidental source spelling or subjective taste.
2. Keep changes narrow. Migrate callers and remove obsolete paths together. Preserve saved data and public formats; do not confuse a clean implementation cutover with permission to discard an old workspace or library.
3. Use [focused checks](openwiki/operations/verification.md). For Rust, run affected locked tests, formatting and Clippy. For adapters use Node 22.18+, `npm ci`, `npm run lint`, `npm run typecheck` and `npm test` in `adapters/`. For a bridge change exercise both consumers. For native UI drive the built app, inspect the rendered state and check restoration, not just compilation.
4. Use temporary libraries and the isolated verification APK. Do not reset a personal package, Keychain, pairing, capture queue or workspace. Report what ran, what passed and what still needs hardware. A simulator, synthetic receipt or ad-hoc signature is not release evidence.

## OpenWiki maintenance is mandatory

In the same change, update the owning page for any change to behavior, setup, contracts, architecture or recovery. Follow [wiki rules](openwiki/INSTRUCTIONS.md). Append meaningful changes and decisions to [CHANGELOG](openwiki/CHANGELOG.md), including why, evidence and remaining limits. Add reusable failure lessons to [LEARNINGS](openwiki/LEARNINGS.md) and the owning check or runbook. Correct old conclusions by appending history and updating current guidance. Keep dated narratives out of this file. Never copy private transcripts into the repository.

## Before commit or publication

Review status and staged changes path by path. Stage explicit files only, never `git add .` or `git add -A`. Keep lockfiles intentional. Exclude secrets, certificates, tokens, real notes, media, device IDs, databases, backups, exports, generated bindings, APKs, build trees, local settings, traces and test screenshots. Reviewed synthetic fixtures belong in `fixtures/`. See [.gitignore](.gitignore). Split unrelated work into meaningful commits, no co-author trailer. Push only when requested. Keep [GPL-3.0-only](LICENSE) terms intact.
