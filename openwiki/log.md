# Documentation log

[Wiki index](index.md) · [Maintenance rules](INSTRUCTIONS.md)

## 2026-12-27 — Initial library guide

Added the [first-note walkthrough](quickstart.md), architecture and API references, device and recovery runbooks, and a [record of verification limits](project/status-and-evidence.md). Separated the original upload workflow from optional mirror access and the Swift integration test from a desktop application.

## 2026-12-27 — Sira

Named the library Sira. The [public overview](../README.md) links to the quickstart and explains which interfaces are available. Existing library paths, the `knowledge` command and the Android application ID remain unchanged.

## 2026-12-29 — Native workspace and historical record

Updated the quickstart, native client reference, verification, repository map and evidence limits for Mac Phases 0–3. Added [workspace architecture](architecture/workspace.md), the [agent contract](../AGENTS.md), [changelog](CHANGELOG.md) and [learnings](LEARNINGS.md). Backfilled the five available project sessions, separating implemented changes from proposals and historical checks from current coverage.

## 2026-12-29 — Public repository guide

Separated the learning vision from the available source preview in the [index](index.md), kept the [quickstart](quickstart.md) as the README's setup destination, and documented per-clone hook setup and [commit policy verification](operations/verification.md#commit-policy). The required GitHub check remains a manual step after observing the workflow.

## 2026-12-29 — Contribution guidance

Linked the [quickstart](quickstart.md#contribute) to guidance on first contributions, AI-assisted changes and review evidence.

## 2026-12-29 — Community and release guidance

Added support and security routes to the [index](index.md) and documented [PR checks and draft review](operations/verification.md#pull-request-checks-and-preview-drafts).

## 2026-12-30 — Brand assets

Linked the [identity guide](../docs/brand-guidelines.md) from the index and documented where to use each preview image.

## 2026-12-30 — Rust dependency compatibility

Recorded the [cursor and terminal QR compatibility changes](CHANGELOG.md#2026-12-30--preserve-cursor-and-enrollment-compatibility).

## 2026-12-30 — Dependency updates

Documented the [version-update queue and separate security updates](operations/verification.md#pull-request-checks-and-preview-drafts).

Updated [CI setup and branch retention](operations/verification.md#pull-request-checks-and-preview-drafts) after the grouped Actions PR was retired.

## 2026-12-29 — Android sync results

Documented [separate delivery and refresh outcomes](architecture/sync.md) and when the phone updates Inbox status.

## 2026-12-29 — Offline mirror recovery

Documented [offline upgrades and replacement](architecture/sync.md#offline-recovery), [native refresh outcomes](reference/clients.md), [host measurements](project/status-and-evidence.md#offline-mirror-measurements) and the difference between committing and cleaning up attachments.

## 2026-12-29 — Mirror scalability

Recorded [before and after measurements](project/status-and-evidence.md#after-indexing-the-mirror-and-grouping-search-aliases) and the [SQL growth regression check](LEARNINGS.md).

## 2026-12-29 — Incremental edits

Documented [checkpoint negotiation and recovery](architecture/sync.md#offline-recovery), [mixed-library costs](project/status-and-evidence.md#incremental-document-edits) and the sequence-range regression.

## 2026-12-30 — Native read consent

Updated [pairing steps](operations/devices.md), [session authorization](architecture/sync.md), [desktop bindings](reference/clients.md) and [Inbox review behavior](architecture/workspace.md#inbox-and-focus).

Recorded the [in-app QR flow](operations/devices.md) and [physical approval and withdrawal checks](operations/verification.md#native-consent-and-review).

## 2026-12-30 — Bundled SQLite upgrade checks

Added [recovery verification guidance](operations/recovery.md#verifying-a-bundled-sqlite-upgrade) for upgrades that change the bundled SQLite build.

## 2026-12-30 — Android build requirements

Documented [SDK 37 setup and the device-free Gradle configuration check](operations/verification.md#android-build-and-instrumentation), and linked the setup from the device guide.

Recorded how to [keep Node declarations aligned with the adapter runtime](operations/verification.md#pull-request-checks-and-preview-drafts).

## 2026-12-30 — Adapter toolchain

Updated [`adapters/package.json`](../adapters/package.json) source line bounds and check lists in [verification](operations/verification.md) and [agents](reference/agents.md) after switching `typecheck` to `tsrs --noEmit --fast`, `test` to `oxnode --test`, and adding `lint` via [`@cloudflare/oxlint-config`](../adapters/oxlint.config.ts) (Node 22.18+).

Documented the [Android Library launch and share return path](reference/clients.md) and moved [pairing instructions](operations/devices.md) under Settings.

Added [launcher and widget entry instructions](reference/clients.md) for the existing phone draft.

Recorded the [receiver-off Library check](operations/verification.md#choose-the-boundary), deferred TalkBack and distinguished Inbox status from notification routing.

Documented [optional delivery alerts](reference/clients.md) and [notification verification](operations/verification.md#choose-the-boundary).

Recorded the physical Android 17 prompt and shade result and added the [manual alert check](operations/verification.md#choose-the-boundary).

Documented [offline multi-photo recovery](operations/devices.md) and the emulator checks for interrupted drafts.

Documented [manual recognition and saved comparisons](operations/devices.md), including which text reaches Mac review.

Documented [capture corrections](reference/clients.md), the [claim boundary](architecture/sync.md) and [recovery rules](operations/recovery.md).

Recorded the [physical offline gate](operations/devices.md#physical-offline-gate) and [Android-to-Mac evidence](project/status-and-evidence.md#offline-capture-and-correction).

Documented [phone history](architecture/sync.md#phone-history), [client paging](reference/clients.md) and [review checks](operations/devices.md#checking-inbox-history).

Added the [offline reader workflow](operations/devices.md#reading-offline), [native read contract](reference/clients.md) and [emulator evidence](project/status-and-evidence.md#offline-reader).

Documented the [one-time Mac certificate check](operations/devices.md), [TLS trust boundary](architecture/sync.md) and [strict Android lint checks](operations/verification.md#android-build-and-instrumentation).

Documented the [Android package change and existing data limits](operations/devices.md), and updated isolated instrumentation commands and native source links.

Recorded [collection and passage contracts](reference/clients.md#collections-and-connected-reading), the Mac bundle identity and the retained Android screen alternatives.

Recorded the [Android release review](project/status-and-evidence.md#android-release-review), separating physical results, host measurements and unverified recovery paths.

Added the [two-network procedure](operations/devices.md#background-retry-on-a-second-network), bounded delivery semantics and restored quote restrictions, with verification outcomes and remaining limits.

Documented [rotating pairing codes and Obtainium](operations/devices.md), [populated upgrades and signing](operations/verification.md#android-release-candidate), and the separate native, emulator and publication evidence.
