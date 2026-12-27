#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
output="$PWD/target/mac-client"
host=$(rustc -vV | sed -n 's/^host: //p')
build="$output/$host/debug"
mkdir -p "$output/swift"
cargo rustc --locked -p android-bridge --lib --crate-type staticlib --features desktop --target "$host" --target-dir "$output"
cargo run --locked -p android-bridge --features bindgen --bin uniffi-bindgen --target "$host" --target-dir "$output" -- \
    generate --library "$build/liblearning_bridge.a" --language swift --out-dir "$output/swift" --no-format
swiftc -parse-as-library -I "$output/swift" -Xcc "-fmodule-map-file=$output/swift/learning_bridgeFFI.modulemap" \
    "$build/liblearning_bridge.a" -framework Security -liconv "$output/swift/learning_bridge.swift" \
    crates/android/tests/DesktopClient.swift -o "$output/desktop-client-test"
"$output/desktop-client-test"
