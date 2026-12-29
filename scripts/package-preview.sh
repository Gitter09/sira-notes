#!/usr/bin/env bash
set -euo pipefail
version=${1:?expected vMAJOR.MINOR.PATCH}
[[ $version =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
cargo build --locked --release -p knowledge
out=$(mktemp -d)
name="sira-$version"
git archive --format=tar.gz --prefix="$name/" -o "$out/$name-source.tar.gz" HEAD
tar -czf "$out/$name-cli-$(rustc -vV | sed -n 's/^host: //p').tar.gz" LICENSE -C target/release knowledge
cd "$out"
shasum -a 256 ./*.tar.gz > SHA256SUMS
shasum -a 256 -c SHA256SUMS >&2
printf '%s\n' "$out"
