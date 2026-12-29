#!/bin/sh
set -eu
hook=$(dirname "$0")/../.githooks/commit-msg
printf '%s\n' "$3" | "$hook" /dev/stdin
commits=$(git rev-list "$1..$2")
for sha in $commits; do
    if ! git show -s --format=%B "$sha" | "$hook" /dev/stdin; then
        echo "Invalid commit: $sha" >&2
        exit 1
    fi
done
