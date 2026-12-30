#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
output="$PWD/target/mac-client"
host=$(rustc -vV | sed -n 's/^host: //p')
build="$PWD/target/debug"
mkdir -p "$output/swift"
# Build bundled SQLite and OpenSSL for the same minimum OS as Swift.
export MACOSX_DEPLOYMENT_TARGET=14.0
export CFLAGS="${CFLAGS:-} -mmacosx-version-min=14.0"
cargo rustc --locked -p android-bridge --lib --crate-type staticlib --features desktop --target-dir "$PWD/target"
cargo run --locked -p android-bridge --features bindgen --bin uniffi-bindgen --target-dir "$PWD/target" -- \
    generate --library "$build/liblearning_bridge.a" --language swift --out-dir "$output/swift" --no-format
arch="${host%%-*}"
[[ "$arch" != aarch64 ]] || arch=arm64
swift_args=(-swift-version 5 -target "$arch-apple-macos14.0" -parse-as-library
    -I "$output/swift" -Xcc "-fmodule-map-file=$output/swift/learning_bridgeFFI.modulemap"
    "$build/liblearning_bridge.a" -framework Security -liconv "$output/swift/learning_bridge.swift")
swiftc "${swift_args[@]}" \
    crates/android/tests/DesktopClient.swift -o "$output/desktop-client-test"
"$output/desktop-client-test"

app="$output/Sira.app"
resources="$app/Contents/Resources"
mkdir -p "$app/Contents/MacOS" "$resources"
brand="$PWD/assets/brand"
artwork=$(mktemp -d "$output/brand.XXXXXX")
trap 'rm -rf "$artwork"' EXIT
iconset="$artwork/Sira.iconset"
mkdir "$iconset"
sips -s format png "$brand/sira-app-icon-mac.svg" --out "$artwork/icon.png" >/dev/null
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        pixels=$((size * scale))
        suffix=""
        if [[ "$scale" == 2 ]]; then suffix="@2x"; fi
        sips -z "$pixels" "$pixels" "$artwork/icon.png" --out "$iconset/icon_${size}x${size}${suffix}.png" >/dev/null
    done
done
iconutil -c icns "$iconset" -o "$resources/Sira.icns"
for appearance in light dark; do
    wordmark="sira-wordmark-$appearance"
    sips -s format png "$brand/$wordmark.svg" --out "$resources/$wordmark.png" >/dev/null
done
swiftc "${swift_args[@]}" mac/*.swift -o "$app/Contents/MacOS/Sira"
cp mac/Info.plist "$app/Contents/Info.plist"
codesign --force --sign - "$app"
