---
type: runbook
title: Pair and sync Android with a Mac
description: Build Android, pair on a trusted LAN, and recover failed transfers.
status: active
tags: [android, mac, pairing, recovery]
sources:
  - repo://android/app/src/main/java/local/learning/CaptureScreen.kt#L66-L75
  - repo://android/app/src/main/java/local/learning/CaptureViewModel.kt#L92-L107
  - repo://scripts/build-android.sh#L1-L20
  - repo://docs/verification/android-mac.md#L5-L28
  - repo://crates/receiver/src/lib.rs#L241-L331
  - repo://android/app/src/main/java/local/learning/SyncPanel.kt#L73-L177
  - repo://android/app/src/main/java/local/learning/TransferWorker.kt#L57-L125
  - repo://android/app/src/androidTest/java/local/learning/TransferTest.kt#L12-L60
  - repo://crates/receiver/tests/android.rs#L1-L106
---

# Pair and sync Android with a Mac

[Wiki index](../index.md) · [Sync and privacy](../architecture/sync.md) · [Native clients](../reference/clients.md)

**Capture offline.** Use **Import photos** to select several images at once. Each successful copy joins the same private draft as your text, shared link, recording and source details. If access expires, select only the missing photos again. After an interruption, reopen Capture to check which copies finished. Denying microphone access leaves the draft intact. Recognition runs only when requested from Inbox.

1. Set up the [Android build toolchain](verification.md#android-build-and-instrumentation). Run `./scripts/build-android.sh` from the repository root with Rust and `cargo ndk` available. It generates Kotlin bindings and `arm64-v8a`/`x86_64` libraries. In `android/`, run `./gradlew :app:assembleDebug`. Install the debug build on your intended device for personal use. For automated verification, skip personal setup and use the [isolated build instructions](../../docs/verification/android-mac.md).
2. On a trusted LAN, open **Inbox → Devices → Start Receiving** on the Mac. From Android Library, tap **Settings → Devices → Scan Mac QR code**, allow camera access and fit the whole code inside the frame. Check the Mac address before continuing. Decoding works offline; pairing needs the local network. You can also paste a private enrollment directly in Sync. Never open it in a browser. The code expires after five minutes.
3. **Pair and send pending captures** sends every queued capture to that Mac. Check the phone ID on both screens before choosing **Allow Uploads**. This does not allow library reads.
4. Optional: match the phone ID and certificate fingerprint in Android **Sync** with the entry in **Devices**. Choose **Allow Library Access** only for the intended phone. This shares the entire visible text library, including conversations, history and evidence, plus attachments on demand. Keep Devices open and tap **Sync now** on Android.
5. **End Library Access** denies new read requests but still permits uploads. It cannot recall a response already authorized or erase offline copies. Stop receiving or close Devices to end this run. Restarting and re-pairing both require fresh read approval.

For terminal pairing instead, run `knowledge --library "$LIB" receive --pair` and confirm the expected phone interactively. For later sessions use `receive` without `--pair`; add `--mirror "$ORIGIN"` only for [authorized reads](../architecture/sync.md).

If delivery remains pending, check permission, LAN reachability and the receiver. If only its address changed, use **Update address** with `https://IPv4:port`; don't re-pair just for an address change. If the TLS identity changed, verify the Mac before re-pairing. To revoke, stop the receiver and run `knowledge --library "$LIB" receive --revoke "$ORIGIN"` with the phone origin UUID. Forget the pairing on Android to clear its mirror without removing local captures.

Test with the isolated `deviceTest` APKs, never the personal app. With an empty verification app, authorized `adb`, selected `ANDROID_SERIAL`, Local Network access and `TEST_ADDRESS` set to the Mac LAN IPv4 address, run `cargo test -p receiver --test android -- --ignored --nocapture`. It exercises lost-ack replay, mirror reads, attachment fetch and backup/restore against a disposable library.

See the [library guide](../../docs/knowledge.md).
