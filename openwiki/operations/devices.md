---
type: runbook
title: Pair and sync Android with a Mac
description: Build Android, pair on a trusted LAN, and recover failed transfers.
status: active
tags: [android, mac, pairing, recovery]
sources:
  - repo://android/app/src/main/java/app/sira/android/ReaderScreen.kt#L66-L235
  - repo://android/app/src/androidTest/java/app/sira/android/NavigationTest.kt#L32-L68
  - repo://android/app/src/main/java/app/sira/android/InboxScreen.kt#L63-L211
  - repo://android/app/src/androidTest/java/app/sira/android/TransferTest.kt#L121-L235
  - repo://crates/receiver/tests/android.rs#L38-L153
  - repo://android/app/src/main/java/app/sira/android/InboxScreen.kt#L245-L302
  - repo://android/app/src/main/java/app/sira/android/InboxScreen.kt#L154-L234
  - repo://android/app/src/main/java/app/sira/android/DraftStore.kt#L134-L170
  - repo://android/app/src/main/java/app/sira/android/CaptureScreen.kt#L66-L75
  - repo://android/app/src/main/java/app/sira/android/CaptureViewModel.kt#L92-L107
  - repo://scripts/build-android.sh#L1-L20
  - repo://docs/verification/android-mac.md#L5-L28
  - repo://crates/receiver/src/lib.rs#L241-L331
  - repo://android/app/src/main/java/app/sira/android/SyncPanel.kt#L73-L240
  - repo://android/app/src/main/java/app/sira/android/TransferWorker.kt#L57-L125
  - repo://android/app/src/androidTest/java/app/sira/android/TransferTest.kt#L12-L60
  - repo://crates/receiver/tests/android.rs#L1-L106
---

# Pair and sync Android with a Mac

[Wiki index](../index.md) · [Sync and privacy](../architecture/sync.md) · [Native clients](../reference/clients.md)

**Capture offline.** Use **Import photos** to select several images at once. Each successful copy joins the same private draft as your text, shared link, recording and source details. If access expires, select only the missing photos again. After an interruption, reopen Capture to check which copies finished. Denying microphone access leaves the draft intact. Recognition runs only when requested from Inbox.

**Review a photo.** In Inbox, tap **Recognize photo text** below the specific photo. Compare the original and read-only machine extraction with **Reviewed text**. **Save reviewed text** creates a linked capture without changing the original or the current draft. Only your reviewed text and source link travel in that addition. **Compare with original** reopens the saved comparison on this phone. Older reviews have no retained machine text. Cancel discards the unsaved review.

**Correct a saved capture.** In Inbox, tap **Correct capture** to change the comment, URL or reading details. If delivery has started, or the capture came from an older installation or backup, include a comment. **Save correction** then creates a linked follow-up. Otherwise it revises the unsent capture in place. The original media and any unfinished composer draft stay intact.

1. Set up the [Android build toolchain](verification.md#android-build-and-instrumentation). Run `./scripts/build-android.sh` from the repository root with Rust and `cargo ndk` available. It generates Kotlin bindings and `arm64-v8a`/`x86_64` libraries. In `android/`, run `./gradlew :app:assembleDebug`. Install the debug build on your intended device for personal use. For automated verification, skip personal setup and use the [isolated build instructions](../../docs/verification/android-mac.md).
2. On a trusted LAN, open **Inbox → Devices → Start Receiving** on the Mac. In Android **Settings → Devices → Scan pairing code**, allow camera access. Hold the whole white border inside the outline while the codes rotate. The count advances as the phone reads each distinct part; missed codes repeat. Check the Mac address before continuing. Older phones can use **Use one code for older phones**. Decoding works offline; pairing needs the local network. You can also paste a private enrollment directly in Devices. Never open it in a browser. The code expires after five minutes.
3. **Pair and send pending captures** sends every queued capture to that Mac. Check the phone ID on both screens before choosing **Allow Uploads**. This does not allow library reads.
4. Optional: match the phone ID and certificate fingerprint in Android **Sync** with the entry in **Devices**. Choose **Allow Library Access** only for the intended phone. This shares the entire visible text library, including conversations, history and evidence, plus attachments on demand. Keep Devices open and tap **Sync now** on Android.
5. **End Library Access** denies new read requests but still permits uploads. It cannot recall a response already authorized or erase offline copies. Stop receiving or close Devices to end this run. Restarting and re-pairing both require fresh read approval.

**Already paired before the certificate update?** Update the Mac first. Start receiving for the same library, scan or paste its new code under **Settings → Devices**, then choose **Verify Mac and resume sync**. No new upload approval is needed. Until then, sync pauses but offline reading and capture still work. If interrupted, reopen Devices and retry if prompted. A different library or certificate is rejected. Do not use **Forget Mac** to retry: that removes the offline copy. If the address changed, use **Update address** separately.

For terminal pairing instead, run `knowledge --library "$LIB" receive --pair` and confirm the expected phone interactively. For later sessions use `receive` without `--pair`; add `--mirror "$ORIGIN"` only for [authorized reads](../architecture/sync.md).

If delivery remains pending, check permission, LAN reachability and the receiver. If only its address changed, use **Update address** with `https://IPv4:port`; don't re-pair just for an address change. If the TLS identity changed, verify the Mac before re-pairing. To revoke, stop the receiver and run `knowledge --library "$LIB" receive --revoke "$ORIGIN"` with the phone origin UUID. Forget the pairing on Android to clear its mirror without removing local captures.

Test with the isolated `deviceTest` APKs, never the personal app. With an empty verification app, authorized `adb`, selected `ANDROID_SERIAL`, Local Network access and `TEST_ADDRESS` set to the Mac LAN IPv4 address, run `cargo test -p receiver --test android -- --ignored --nocapture`. It exercises lost-ack replay, mirror reads, attachment fetch and backup/restore against a disposable library.

**Changing Android package identity:** `app.sira.android` is a separate installation from the old `local.learning` app. It does not inherit drafts, pending captures, pairing or the offline mirror. Keep the old app installed until you have recovered any unsent work. Use the separate `app.sira.android.verification` app for checks.

## Updates with Obtainium

Sira is still a source preview. After a signed APK is published, use **Add app** in [Obtainium](https://github.com/ImranR98/Obtainium) with `https://github.com/Gitter09/sira-notes`, or open `obtainium://add/https://github.com/Gitter09/sira-notes` on Android. Select the universal `sira-v…apk`, not a source archive. Prereleases require opting in. No public APK means there is no update to install yet.

Android requires the same package and signing identity for an in-place update. A debug installation cannot switch to a different release certificate in place. **Do not uninstall to work around this:** it can erase drafts, local captures and pairing. Keep using the original signer until a safe migration is available.

## Reading offline

After an authorized sync, turn off the Mac receiver. In Library, search for a passage or browse Notes, Sources, Conversations and Boards. Tap a result to read selectable text. **Reading appearance** adjusts text size and line spacing. Back returns to your search. **Continue reading** and **Recently opened** resume the saved revision; use Browse to open the current one. The phone keeps 16 recent positions and up to 48 pins. Forgetting or replacing the Mac clears them.

The timestamp is the last successful refresh. A failed refresh or withdrawal leaves the previous offline copy readable. If an original is missing, its locator remains visible. Start receiving on the Mac, confirm read access and tap **Download original**. Search and opening a page never fetch files.

The isolated transfer check stops the receiver before opening Library. Search **old address**, open **DNS cache lifetime**, scroll, visit Capture and return. Recreate the activity and check the same passage. Open **Inbox → Open resulting note** and verify the linked explanation. A hidden result must have no open action.

## Checking Inbox history

With upload permission alone, check **Delivered** for a receipt and **Review: Unknown** for a new pairing. Use **Retry all pending** to retry the queue, not just one row. With library access, process the capture on Mac and refresh. Check the same original in **Processed**. Archive it and check both **Processed** and **Archived**; restore it and check only Archived loses the row. Withdraw access and verify another sync does not advance the snapshot time.

## Background retry on a second network

With two trusted networks, USB debugging, an empty verification install and the same permissions and environment as the physical transfer test, run `SIRA_ROAM=1 cargo test --locked -p receiver --test android -- --ignored --nocapture` in an interactive terminal. Do not use a reverse tunnel. At the prompt, leave the queued thought in the background through a failed attempt. Move both devices to the second LAN and enter the Mac’s new private IPv4 address. The harness updates the address without changing identity. It waits up to five minutes for WorkManager, not a manual sync.

Expect a restored thought with matching digest, replacement enrollment with an empty second Inbox, removal of the previous key and mirror, and both local originals plus the newer draft. Run ordinary instrumentation immediately afterward. If interrupted, uninstall only the verification packages before retrying.

## Physical offline gate

Use only an empty verification install, with owner approval for airplane mode and disposable enrollment. Keep the phone awake and unlocked. Select one device using `ANDROID_SERIAL`. In airplane mode, run:

```sh
P=app.sira.android.verification
run_case() {
  adb shell am instrument -w -e class "app.sira.android.TransferTest#$1" -e hardware true \
    "$P.test/androidx.test.runner.AndroidJUnitRunner"
}
run_case prepareOfflineCapture
adb shell am force-stop "$P"
adb shell run-as "$P" rm cache/photo.png cache/audio.wav
run_case reopenOfflineCapture
```

Require `OK (1 test)` from each invocation. Restore connectivity before pairing. For a USB-only test, run `adb reverse --no-rebind tcp:42978 tcp:42978` and proceed only if it succeeds. Run `SIRA_PREPARED_CAPTURE=1 TEST_ADDRESS=127.0.0.1 cargo test --locked -p receiver --test android -- --ignored --nocapture`. The prepared mode must reuse the recovered capture, not create another. Expect one restored Mac capture, the corrected Inbox text and matching hashes. The initial invalid-pin rejection is intentional. Remove only the tunnel you created with `adb reverse --remove tcp:42978` and uninstall both isolated test packages afterward.

See the [library guide](../../docs/knowledge.md).
