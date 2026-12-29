#!/bin/sh
set -eu
root=$(git rev-parse --show-toplevel)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
git init -q
git config user.name Test
git config user.email test@example.invalid
git config commit.gpgSign false
git config core.hooksPath "$root/.githooks"
git commit --allow-empty -qm 'docs: start here'
base=$(git rev-parse HEAD)
for subject in 'missing type' 'oops: unknown' 'fix(): empty scope' 'fix:  ' 'fix:no space' 'feat: ' 'fix:bad
feat: valid body'; do
    if git commit --allow-empty -qm "$subject" 2>/dev/null; then
        echo "Accepted invalid subject: $subject" >&2
        exit 1
    fi
done
git commit --allow-empty -qm 'feat(mac)!: change shortcuts' -m 'BREAKING CHANGE: use the new binding'
"$root/scripts/check-commits.sh" "$base" HEAD 'feat: valid title'
if "$root/scripts/check-commits.sh" "$base" HEAD 'bad title' 2>/dev/null; then exit 1; fi
git commit --allow-empty --no-verify -qm 'bad intermediate commit'
git commit --allow-empty -qm 'fix: valid tip'
if "$root/scripts/check-commits.sh" "$base" HEAD 'fix: valid title' 2>/dev/null; then exit 1; fi
echo 'Commit policy checks passed'
