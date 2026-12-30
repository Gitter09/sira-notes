# Contributing to Sira

Thanks for helping people learn in their own way. A useful contribution can be as small as telling us where you got stuck. If you followed the Mac quickstart and couldn't get a source beside your note, we'd like to know which step lost you.

[Report a bug](https://github.com/Gitter09/sira-notes/issues/new?template=bug_report.yml) · [Suggest a workflow](https://github.com/Gitter09/sira-notes/issues/new?template=feature_request.yml) · [Set up locally](#set-up-locally) · [Open a pull request](#open-a-pull-request)

## Where to start

Search [issues](https://github.com/Gitter09/sira-notes/issues?q=is%3Aissue) and [pull requests](https://github.com/Gitter09/sira-notes/pulls?q=is%3Apr), including closed ones. If someone has already reported the problem, add what you learned there.

- **No code required.** Try a guide on a fresh checkout, confirm a bug on another device, or suggest clearer wording for a confusing action.
- **Found a bug?** Include your platform, OS, Sira version or commit, steps to reproduce, and what you expected versus what happened. If a save or transfer went wrong, tell us what remained on each device.
- **Have a small fix?** A focused patch for a typo, broken example or reproducible bug can go straight to a PR.
- **Proposing a bigger change?** For a new workflow, redesign, storage migration or permission change, open an issue first. Describe what you're trying to learn, where the current tools fall short and what success looks like. Compare it with the [product direction](PRODUCT.md) before building.

Use invented examples. Keep personal notes, transcripts, device identifiers, credentials and library files out of issues, screenshots and commits. [Report vulnerabilities privately](SECURITY.md). Follow the [code of conduct](CODE_OF_CONDUCT.md) and see [Support](SUPPORT.md) for questions and early ideas.

## Set up locally

[Fork Sira](https://github.com/Gitter09/sira-notes/fork), clone your fork and create a branch from the latest upstream `main`. With the GitHub CLI:

```sh
gh repo fork Gitter09/sira-notes --clone
cd sira-notes
git switch -c fix/source-preview
```

Choose the part you're changing. You don't need both native toolchains to fix a guide or work on one client.

| Area | Start here | Check your change |
| --- | --- | --- |
| Mac | [Build the sample workspace](openwiki/quickstart.md#try-the-native-mac-workspace) with Xcode command-line tools, rustup and Perl | [Run the native checks](openwiki/operations/verification.md#native-mac-checks), try the interaction and reopen the workspace. |
| Android | [Build and pair a test device](openwiki/operations/devices.md) | Use the isolated verification app. Say which steps ran on hardware. |
| Rust and CLI | [Try a temporary library](openwiki/quickstart.md#try-the-cli) | Run the affected locked tests, formatting and Clippy. For example: `cargo test --locked -p kernel --test recall`. |
| OMP and Pi | [Review an exchange](openwiki/reference/agents.md) | Build the Mac CLI with `cargo build --locked -p knowledge`. With Node 22.18+, run `npm ci`, `npm run lint`, `npm run typecheck` and `npm test` in `adapters/`. |
| Documentation | [Find the owning guide](openwiki/index.md) | Follow the changed steps and check links and source references. |

Use a disposable library with synthetic data. Never point `SIRA_HOME` at a personal library or reset a paired phone to reproduce a bug.

## Make the change

Keep one problem per PR. Follow the [repository map](openwiki/project/repository-map.md) to find the owner of a behavior. Rust owns library rules and persistence. Swift and Kotlin own native interaction. For a shared API change, regenerate bindings through the build and check both clients.

For a bug fix, add a regression case that fails before the fix. For a workflow change, update the relevant [OpenWiki guide and history](openwiki/INSTRUCTIONS.md). Keep unrelated formatting and refactors out of the patch.

## AI-assisted contributions

You’re welcome to use AI tools. You’re responsible for the patch, the evidence you submit and the review conversation.

- **Give the agent a narrow task.** Start with [Sira’s agent instructions](AGENTS.md). Set boundaries on files, permissions and data. Don’t let a tool enroll devices, publish changes or access a real library without explicit authorization.
- **Keep private material out of prompts.** Use synthetic notes and conversations. Don’t send credentials, personal data, private logs or someone else’s unpublished work to a model.
- **Review every change.** Remove unrelated edits and unnecessary dependencies. Check generated APIs, citations and licensing against the original sources. If you can’t explain a change, leave it out.
- **Verify the result yourself.** Reproduce reported failures and inspect test output. Don’t submit speculative bug reports, invented screenshots or an agent’s claim that checks passed.
- **Disclose any AI assistance in the PR description.** Briefly describe how you used it and what you independently verified. This includes autocomplete and editing help. If you used no AI, write “None”.

## Commits

Use [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) for **every commit and the PR title**. The format is `type(scope)!: description`. Scope is optional; `!` marks a breaking change. Explain breaking changes and migration steps in the body. Multiline bodies and footers are welcome.

```text
fix(mac): keep the source visible when switching notes
docs: clarify Android setup
feat(sync)!: require a new pairing grant
```

Allowed types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`.

To catch mistakes before pushing, check for existing hooks:

```sh
git config --show-origin --get core.hooksPath
git rev-parse --git-path hooks
```

If the first command prints nothing, inspect the directory from the second. If you have custom hooks, keep them and call `.githooks/commit-msg "$1"` from your existing `commit-msg` hook, propagating failures. Otherwise enable Sira's hooks for this clone:

```sh
git config --local core.hooksPath .githooks
```

To correct the latest subject, use `git commit --amend`. For an earlier commit, use interactive rebase on your own branch and mark it `reword`. If you change validation itself, run `scripts/test-commits.sh`.

## Open a pull request

**Every PR requires a human-written summary.** Write it yourself, without AI, even if the rest of the contribution was AI-assisted. Explain what changed and why in your own words.

Target `main` and fill in the [PR template](.github/pull_request_template.md). Link the issue if there is one. Explain what a learner can do now, list the [checks you ran](openwiki/operations/verification.md) and call out anything untested. For visual changes, include a before/after example with sample data. For changes to saved data or access, explain recovery and permission changes.

Keep your branch current while addressing feedback. GitHub requires the **Conventional Commits** check and an up-to-date branch. Maintainers use **Rebase and merge**. GitHub automatically deletes merged branches hosted in this repository, not branches in your fork or local checkout.
