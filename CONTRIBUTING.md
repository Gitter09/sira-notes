# Contributing to Sira

Start with the [Mac or CLI quickstart](openwiki/quickstart.md) or the [Android setup guide](openwiki/operations/devices.md). Use a disposable library and synthetic data. Run the [focused checks](openwiki/operations/verification.md) for your change and report what you ran in your pull request.

## Commits and pull requests

Use Conventional Commits for every new commit and the PR title: `type(scope)!: description`, with optional scope and `!` for breaking changes. Allowed types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`. Multiline bodies and footers are welcome.

- `feat(mac): open a source beside a note`
- `docs: clarify Android setup`
- `fix(sync)!: reject obsolete receipts`

Before enabling the repository's `commit-msg` hook in a clone, check the current setting and inspect the hooks in use:

```sh
git config --show-origin --get core.hooksPath
```

If set, inspect the reported hooks directory. If unset, inspect the default directory from `git rev-parse --git-path hooks`. Keep any existing setup you rely on; don't replace it silently. Once `.githooks/commit-msg` is present and you've confirmed the switch won't disable hooks you need, opt in for this clone with `git config --local core.hooksPath .githooks`.

If you change commit validation, run `scripts/test-commits.sh` from the repository root. If a PR commit needs a new subject, use `git rebase -i` and mark that commit `reword`; don't rewrite `main`. Submit changes through a PR. Use GitHub's **Rebase and merge** after the checks pass to retain individual commits.
