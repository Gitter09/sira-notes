---
type: runbook
title: Verification and troubleshooting
description: Focus checks on the failing boundary and protect the original library.
status: active
tags: [tests, troubleshooting, safety]
sources:
  - repo://crates/kernel/tests/foundation.rs#L26-L38
  - repo://crates/kernel/tests/foundation.rs#L220-L260
  - repo://crates/kernel/src/mirror.rs#L544-L579
  - repo://crates/kernel/tests/recall.rs#L79-L87
  - repo://crates/android/tests/DesktopClient.swift#L3-L27
  - repo://adapters/package.json#L1-L22
  - repo://docs/knowledge.md#L38-L44
  - repo://docs/verification/android-mac.md#L14-L24
  - repo://scripts/build-mac.sh#L8-L27
  - repo://crates/receiver/Cargo.toml#L9-L12
  - repo://mac/App.swift#L6-L11
  - repo://mac/App.swift#L42-L81
  - repo://mac/App.swift#L97-L118
  - repo://mac/App.swift#L252-L277
  - repo://mac/App.swift#L329-L365
  - repo://mac/Checks.swift#L9-L24
  - repo://scripts/test-commits.sh#L1-L24
  - repo://.github/workflows/checks.yml#L64-L91
  - repo://android/app/build.gradle.kts#L1-L49
  - repo://android/gradle/libs.versions.toml#L1-L6
  - repo://android/gradle/wrapper/gradle-wrapper.properties#L3-L3
  - repo://docs/superpowers/specs/2026-12-29-public-repository-design.md#L3-L7
---

# Verification and troubleshooting

[Wiki index](../index.md) · [Evidence and limits](../project/status-and-evidence.md)

## Choose the boundary

Run only the relevant command from the repository root. The desktop smoke test needs Swift on macOS. For adapter tests, build the CLI first on macOS with `cargo build --locked -p knowledge`. Use Node 22.18+ and install dependencies from the lockfile with `npm --prefix adapters ci`.

```sh
cargo test -p kernel --test recall --test views
cargo test -p kernel --test foundation concurrent_edits_publish_only_the_winner
cargo test -p kernel --lib storage_full_rolls_back
npm --prefix adapters run lint
npm --prefix adapters run typecheck
npm --prefix adapters test
```

The concurrent edit case expects one conflict. The storage case sets a page limit on a temporary database, reopens the old mirror and retries. Neither requires filling your disk or interrupting a real transfer. For direct Wi-Fi, follow the [device runbook](devices.md); ordinary Rust tests skip that hardware case.

The ignored receiver Android test seeds a multi-passage DNS note, pairs the empty verification package and processes a delivered capture. It stops the listener before a second instrumentation run. Keep the phone awake and unlocked through both runs. Check [offline reading](devices.md#reading-offline), pinning, a no-match query, and an uncached original. Use only a disposable verification install: the test removes its pairing and phone library. If interrupted between runs, remove only the test packages before retrying.

Run `DeliveryNotificationTest` with notification permission already granted on the isolated emulator to exercise opt-in, private notification text and the posted action. Without permission the posting case skips; routing and missing-capture checks still run. Verify that a rejected receipt and a pending retry never notify. Check TalkBack focus and save on a disposable emulator. Launcher widget placement and spoken output need separate observation.

For a populated upgrade, install the prior `deviceTest` APK and current instrumentation APK on an empty verification device. Build but **do not install** the new `:app:assembleDeviceTest` APK. Set `SIRA_UPGRADE=1` for the ignored Android receiver test above. It stages a paired mirror, draft and reading position, installs the new APK in place, verifies the identity and data, simulates an unfinished pairing write and runs the offline reader. Use distinct builds signed with the same key.

### Android release candidate

With build-tools 37.0.0 and the Android toolchain, set `SIRA_KEYSTORE` to an absolute path outside the checkout, `SIRA_KEY_ALIAS` to the stable release alias and `SIRA_CERT_SHA256` to the independently recorded lowercase certificate digest without separators. Run `scripts/package-android.sh v0.1.0` with the intended tag instead of the example. Enter passwords only at the signer prompt. Version code is `major × 1000000 + minor × 1000 + patch`; minor and patch must be below 1000. Require a higher code than the last published build.

The script prints a private temporary directory containing the verified universal APK and SHA-256 file. Test clean install and update with the same certificate on a disposable device. Only after signing custody, dependency redistribution and release review, attach both files to the matching GitHub release. This is manual; the script does not publish. Check [Obtainium](devices.md#updates-with-obtainium) against the public release before advertising updates.

On a physical phone, enable **Settings → Delivery notifications** in the isolated app and allow the Android prompt. Deliver a synthetic capture to a disposable Mac library. Before removing the fixture, open Library and tap **Capture delivered to Mac → View in Inbox** in the shade. Expect one alert without capture contents, dismissal on tap, the matching original with **Delivered to Mac**, and Back to Library. The ordinary receiver test removes its fixture automatically; it does not wait for this manual tap.

## Native consent and review

Run `cargo test --locked -p receiver --lib --test mirror` and the [isolated transfer check](devices.md). With a separate physical verification phone, save a synthetic photo and audio capture while the Mac is off. Pair through the Mac Devices sheet. Verify uploads work while reads are denied, then match the fingerprint, allow reads, sync and open an attachment. End access: a new download must be denied, and cached text must still open. Restart receiving and check access stays off.

For an already paired verification APK with a refreshed synthetic capture, run this once with `MODE=allowed` and once with `MODE=withdrawn` after **End Library Access**, leaving the receiver on. Set `CAPTURE` to the synthetic capture ID. The test reads the offline copy before and after manual refresh; no Library UI is required.

```sh
adb shell am instrument -w -e class app.sira.android.TransferTest#nativeReadConsent \
  -e nativeConsent "$MODE" -e capture "$CAPTURE" \
  app.sira.android.verification.test/androidx.test.runner.AndroidJUnitRunner
```

In a disposable Mac Inbox, select a capture, open Write Note and edit the draft. Trigger several Inbox refreshes from another window. The draft should remain unchanged; dismissing should reload once. Make the disposable library unavailable for one refresh, then restore it. Expect the previous rows and selection alongside an error, then a successful retry.

## Native Mac checks

On macOS with the Xcode command-line tools, rustup and Perl, build from the repository root:

```sh
bash scripts/build-mac.sh
codesign --verify target/mac-client/Sira.app
```

The script builds the Rust bridge with bundled dependencies targeting macOS 14, generates its Swift bindings, runs the desktop bridge smoke client, and ad hoc signs the rebuilt app. OpenSSL is vendored and statically linked, not taken from Homebrew. Neither the deployment target nor the signature verifies launch on macOS 14.

Quit any running Sira app. Use a separate temporary directory for the self-test; for the exercise and restoration pair, reuse the **same** temporary directory so the second launch can read what the first wrote:

```sh
SIRA=target/mac-client/Sira.app/Contents/MacOS/Sira
SIRA_HOME="$(mktemp -d)" "$SIRA" --self-test

WORKSPACE="$(mktemp -d)"
SIRA_HOME="$WORKSPACE" "$SIRA" --exercise-workspace &&
  SIRA_HOME="$WORKSPACE" "$SIRA" --check-restored
```

The self-test runs checks on scratch data, including phase-specific settings, retrieval and synthetic Inbox processing. The exercise checks native window and pane actions, including splits and mixed Inbox/editor tabs; the second launch verifies persisted workspace state. The exercise requires an empty, private temporary directory, which is no longer empty when the restore check starts. Never use a real library for either check.

For manual verification, start a [disposable workspace](../quickstart.md#try-the-native-mac-workspace). Check Inbox splitting, keyboard focus and pane-level close, then move and reopen a split tab. For end-to-end pairing, use a physical phone and explicitly approve uploads on the Mac; inspect a real capture in Inbox. Neither the built-in checks nor the [earlier Wi-Fi harness](../project/status-and-evidence.md#what-has-run) verifies that Phase 3 phone-to-Inbox path.

## Android build and instrumentation

Use JDK 21 and install `platforms;android-37.1` and `ndk;27.2.12479018` with `sdkmanager`. The Gradle 9.9.4 wrapper runs AGP 9.5.3 with built-in Kotlin and the Kotlin 2.5.0 Compose compiler plugin. Compose 1.13.1 requires compile SDK 37.1. Target SDK is 37; minimum SDK remains 26.

After `./scripts/build-android.sh`, run `./android/gradlew -p android :app:lintDebug :app:lintDeviceTest :app:lintRelease`. Warnings fail the build. Generate the bindings first so the API checks include the code that ships.

For a configuration-only check without generating bindings, compiling or connecting a device, run `./android/gradlew -p android :app:tasks --all` from the repository root. Look for `assembleDeviceTest`, `assembleDeviceTestAndroidTest` and `connectedDeviceTestAndroidTest`. To build the APKs, first run `./scripts/build-android.sh` to generate the Kotlin bindings and native libraries. CI assembles both verification APKs and runs instrumentation on an API 35 emulator. Instrumentation targets `app.sira.android.verification`, never the personal app.

## Commit policy

From the repository root, run [`sh scripts/test-commits.sh`](../../scripts/test-commits.sh). It uses a disposable Git repository to exercise `.githooks/commit-msg`, valid and malformed subjects, a breaking-change footer, an invalid PR title and a bad intermediate commit behind a valid tip. It does not check GitHub settings.

The `.github/workflows/commits.yml` workflow is designed to report **Conventional Commits** on PRs to `main`, validating the title and every introduced commit using trusted base-branch code with read-only permissions and without executing contributor code. Observe it on a PR first, including title edits and force-pushes. Only then should a maintainer manually require PRs and the **Conventional Commits** check on `main`, preserve unrelated protections, and use rebase merging without requiring a second reviewer. Verify direct pushes are blocked. To roll back, remove the requirement before removing the workflow. This guide does not confirm live enforcement.

## Pull request checks and preview drafts

[Verify](../../.github/workflows/checks.yml) checks local Markdown links and fragments, commit hooks, Node 22 adapters, the Rust workspace on macOS, native Mac restoration, preview packaging and Android instrumentation on an API 35 emulator. It does not verify physical pairing, release signing or external links.

[Dependabot](../../.github/dependabot.yml) checks each ecosystem monthly. Minor and patch version updates share a PR; major updates stay separate. Each ecosystem has one open version-update slot, so a stalled major update can delay routine updates. Review compatibility and CI before merging. Security updates are enabled separately in GitHub and do not wait for the monthly schedule or use that slot.

Keep `@types/node` on Node 22 so type checking catches APIs unavailable at runtime. When changing the [adapter engine](../../adapters/package.json), update the CI runtime and Dependabot ignore range together.

GitHub deletes merged head branches in this repository. Close superseded updates with a link to the replacement. The [cleanup workflow](../../.github/workflows/cleanup.yml) runs daily at 04:17 UTC or manually from `main`. It removes unprotected `dependabot/` branches only when the latest PR was closed without merging into `main` and the tip still matches its single Dependabot-authored commit. It skips branches used by open PRs and never checks out PR code. Run `git fetch --prune origin` to remove stale remote-tracking refs, not local work.

Only after the checks pass and a maintainer authorizes a version, tag the reviewed `main` tip as `vMAJOR.MINOR.PATCH`. Run [Draft preview](../../.github/workflows/release.yml) manually on `main` with that existing tag. A mismatch stops the build. The [packager](../../scripts/package-preview.sh) makes a source archive and a Mac CLI archive for the runner architecture. No app or verification APK is distributed.

Before publishing separately, review the generated notes against the [user changelog](../../CHANGELOG.md), check redistribution terms and verify both archives with `shasum -a 256 -c SHA256SUMS` in the download directory. Checksums detect corruption, not authenticity. If verification fails, discard the draft and investigate; never replace published assets silently.

## Diagnose before resetting

| Symptom | First action |
| --- | --- |
| An edit conflicts | Keep the draft, read the new version and compare. Don't change the expected version blindly. |
| Search pages no longer line up | Restart pagination for `stale_cursor`. For known saved text, check library identity and filters before considering `reindex`. |
| Delivery works but the library is missing | Check the separate mirror grant, then run manual sync. An upload receipt is not a mirror checkpoint. |
| The mirror is old after a storage error | Free space outside the library and retry. Don't clear app data: it also contains unsent captures. |
| The restored library seems incomplete | Check the destination and snapshot date. Keep both originals and follow [recovery](recovery.md). |
