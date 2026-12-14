# Versioning

Every pull request merged into `master` gets a version tag `vMAJOR.MINOR.PATCH` and a GitHub Release. There is no merge without a new version: every pull request is at least a PATCH. Nobody tags by hand, and Claude never does: `.github/workflows/tag-on-merge.yml` does it when a pull request is merged.

## How the bump is chosen

The workflow reads the merged pull request's branch type and its labels:

| Pull request | Bump | Example |
|---|---|---|
| Has the `breaking` label | MAJOR (MINOR while on 0.x, see below) | `v1.4.2` → `v2.0.0` |
| Branch `feature/...` | MINOR | `v1.4.2` → `v1.5.0` |
| Branch `fix/...`, `chore/...`, `docs/...`, or no type prefix | PATCH | `v1.4.2` → `v1.4.3` |

- The tag message is the PR title, and the Release notes are the PR body, so the pull request template does double duty as the changelog.
- Before tagging, the workflow writes the version into `Cargo.toml` and `Cargo.lock` and commits that to `master` as `Release vX.Y.Z`. The tag goes on that commit. Never change these versions by hand or on a branch.
- The bump logic lives in `.github/scripts/next-version.sh`, which you can run locally:

  ```sh
  bash .github/scripts/next-version.sh v0.3.1 feature/12-copy-mode-search not-breaking   # v0.4.0
  ```

The branch type says what kind of change it is. That is why the type in the branch name matters (see `.claude/rules/git-workflow.md`): a feature on a `fix/` branch ships as a patch.

## What each bump means

Versions describe the app **as the people who run it see it**, not the code. A huge refactor that behaves the same is a patch, and a one-line change that breaks something they rely on is breaking.

### MAJOR: breaking (`breaking` label)

Something that worked before an update stops working after it, or saved data is lost:

- An existing `config.toml` is rejected, or one of its settings means something else. Unknown keys are an error, so removing or renaming a key is breaking.
- `agents [path]`, `agents handoff` or the `AGENTS_HOME` variable is removed or changes in an incompatible way.
- The repositories, agents, worktrees or theme saved in `state.json` are lost. An unreadable file counts too, because the app then starts fresh.

Not breaking: changed default key bindings, a different look, and changes to `agents hook`, `agents statusline`, the generated hook files or the messages between an agent and the TUI. The app generates and uses those itself.

If a migration or a fallback keeps the old state or usage working, it isn't breaking. That is usually the better choice.

### MINOR: feature (`feature/` branch)

Something new that people can see or use, while everything they have keeps working:

- a new command, dialog, pane action or key binding
- a new setting in `config.toml` with a default that keeps the old behavior
- support for another agent CLI, or a new theme

### PATCH: everything else (`fix/`, `chore/`, `docs/`)

The same product, just more correct or polished: bug fixes, performance work, refactors, tooling, dependencies and documentation.

When a pull request does several things, the biggest bump wins: a feature branch that also breaks something gets the `breaking` label.

## 0.x: before the first stable release

The project stays on major version 0 until its first stable release. While MAJOR is 0:

- `breaking` bumps MINOR instead of MAJOR, so a project that still changes a lot doesn't reach `v40.0.0`.
- Still add the `breaking` label when it applies: it's recorded on the pull request, and it starts to count after `v1.0.0`.

Going to `v1.0.0` is a deliberate step that the user takes by pushing that tag once. Neither the workflow nor Claude does it.

## Where the version shows up

- `agents --version`
- `version` in `Cargo.toml`, which the generated Copilot plugin also uses
- the [releases](https://github.com/woosar/agents/releases) and tags on GitHub

On a branch, the version is the one of the last merge. After a merge, pull `master` to get the `Release vX.Y.Z` commit.
