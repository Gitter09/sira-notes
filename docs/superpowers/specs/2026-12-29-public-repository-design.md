# Sira: public repository design

## 1. Protect main without rewriting history

Apply Conventional Commits to new work. Use one dependency-free validator for the tracked commit-msg hook and a required GitHub pull-request check. Document per-clone activation; never replace an existing hooks path silently. Accept `type(scope)!: description` with optional scope and breaking marker, e.g. `feat(mac): open a source beside a note`. Allow feat, fix, docs, style, refactor, perf, test, build, ci, chore and revert. Preserve multiline bodies and footers.

Check every commit introduced by the PR and its title, including after edits and force-pushes. Use trusted base-branch validation, read-only permissions and no execution of contributor code. Require a PR and passing check on main, with rebase merging to retain individual commits and avoid generated merge subjects. No mandatory second reviewer for a solo maintainer. Land and observe the workflow before requiring it. Preserve unrelated protections. Verify valid and malformed examples, a bad intermediate commit, title edits and direct-push restrictions. Roll back the requirement before removing the check.

## 2. Sell the freedom to change how you learn

**Learn the way you think.** Sira is a composable learning workspace. The learner chooses where to begin and can change methods without starting over. Agents belong throughout the workspace, not in a separate destination. Search, offline access and ownership support that promise.

Proposed GitHub About: **A learning workspace for Mac and Android, built around how you think. Combine writing, diagrams and conversations with agents to understand an idea your way.** Qualify preview status wherever the feature set is described.

Show one question, not three feature cards. Sketch how a browser finds a website. Ask an agent what the sketch misses. Explain the answer in your own words beside it. Show that starting from the conversation works too. Label this as the vision until the entire workflow is usable.

Take the action-led heading from [AFFiNE](https://github.com/toeverything/AFFiNE), the visual demonstration from [Excalidraw](https://github.com/excalidraw/excalidraw), and the screenshot-to-install sequence from [Zed](https://github.com/zed-industries/zed). Use an actual sample workspace image, never a mock presented as shipped functionality. Link to the Mac source preview and Android setup. No Download link until a distributable release exists.

## 3. Make the repository useful to both audiences

Align README, PRODUCT.md, wiki entry points and About. Separate the current preview from the vision: explain sample-only Mac editing, Android capture and optional read-only mirror, reviewed agent excerpts and read-only MCP. Preserve privacy warnings and route technical setup to canonical guides. Verify links, citations and launch instructions.

Give contributors a short setup and commit guide. Ask PR authors what a learner can now do, how they verified it and whether data or permissions change. Ask bug reporters for reproducible steps using synthetic data and feature requesters for the learning workflow they cannot complete. Keep internal agent instructions out of the user journey. Update wiki history with the implemented decisions and evidence. Publish only with authorization.
